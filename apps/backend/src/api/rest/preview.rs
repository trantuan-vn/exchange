use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use chrono::Utc;
use serde_json::Value;

use crate::auth;
use crate::engine::math::{buy_cap, sell_cap};
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::ledger::money::{fill_amounts, FillRates};
use crate::ledger::TaxTreatment;
use crate::models::api::{ApiTaxTreatment, PreviewBasis, PreviewRequest, PreviewResponse};
use crate::models::domain::{Market, OrderType, Side};
use crate::venue;

/// Any authenticated account, approved or not. Writes no `engine_events` and no ledger lines.
#[utoipa::path(
    post,
    path = "/api/preview",
    request_body = PreviewRequest,
    responses(
        (status = 200, description = "Estimated fee, VAT and tax", body = PreviewResponse),
        (status = 400, description = "Invalid request", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Market not found", body = ErrorResponse)
    ),
    tag = "trade"
)]
pub async fn preview(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<PreviewResponse>> {
    let request: PreviewRequest =
        serde_json::from_value(body.clone()).map_err(|_| ExchangeError::InvalidParameter {
            message: "unrecognized preview request".to_string(),
        })?;
    let account =
        auth::authenticate_command(&state.db, &headers, &body, request.account_id).await?;
    let price = request
        .price
        .parse::<u128>()
        .map_err(|_| ExchangeError::InvalidPrice)?;
    let size = request
        .size
        .parse::<u128>()
        .map_err(|_| ExchangeError::InvalidSize)?;
    if price == 0 || size == 0 {
        return Err(ExchangeError::InvalidParameter {
            message: "price and size must be greater than zero".to_string(),
        });
    }
    let market = state.db.get_market(&request.market_id).await?;
    let base = state.db.get_token(&market.base_ticker).await?;

    let snapshot = state.books.get(&market.id).await;
    let best_bid = snapshot
        .as_ref()
        .and_then(|book| book.bids.first())
        .map(|level| level.price);
    let best_ask = snapshot
        .as_ref()
        .and_then(|book| book.asks.first())
        .map(|level| level.price);
    let as_of = snapshot
        .as_ref()
        .map_or_else(Utc::now, |book| book.timestamp);
    let pricing = pricing(
        request.order_type,
        request.side,
        price,
        best_bid,
        best_ask,
        &market,
    )?;

    let now = Utc::now();
    let rates = state.db.fee_rates(&market, now).await?;
    let fee_bps = if pricing.taker {
        rates.taker_fee_bps
    } else {
        rates.maker_fee_bps
    };
    let treatment = TaxTreatment::of(state.db.party_kind_of(account.id).await?);
    let withholding = if request.side == Side::Sell && treatment == TaxTreatment::Withholding {
        match state
            .db
            .effective_tax_parameter(&market.venue_id, now)
            .await?
        {
            Some(parameter) => Some(parameter.withholding()),
            None if market.venue_id == venue::VN => {
                return Err(ExchangeError::InvalidParameter {
                    message: "no tax parameter is in effect".to_string(),
                });
            }
            None => None,
        }
    } else {
        None
    };
    let amounts = fill_amounts(
        pricing.price,
        size,
        base.decimals,
        FillRates {
            buyer_fee_bps: fee_bps,
            seller_fee_bps: fee_bps,
            vat_bps: rates.vat_bps,
            withholding,
        },
    )?;

    let (fee_amount, vat_amount, fee_token, net_quote) = match request.side {
        Side::Buy => (
            amounts.buyer_fee,
            amounts.buyer_vat,
            market.base_ticker.clone(),
            None,
        ),
        Side::Sell => (
            amounts.seller_fee,
            amounts.seller_vat,
            market.quote_ticker.clone(),
            Some(amounts.seller_net.to_string()),
        ),
    };
    let tax_treatment = match (treatment, request.side) {
        (TaxTreatment::CostBasis, _) => ApiTaxTreatment::CostBasis,
        (TaxTreatment::Withholding, Side::Sell) => ApiTaxTreatment::Withholding,
        _ => ApiTaxTreatment::None,
    };
    Ok(Json(PreviewResponse {
        quote_amount: amounts.pay.to_string(),
        fee_amount: fee_amount.to_string(),
        fee_token,
        vat_amount: vat_amount.to_string(),
        tax_amount: amounts.tax.to_string(),
        net_quote,
        fee_schedule_id: rates.schedule_id.map(|id| id.to_string()),
        tax_treatment,
        basis: pricing.basis,
        as_of,
    }))
}

#[derive(Debug, PartialEq, Eq)]
struct Pricing {
    price: u128,
    basis: PreviewBasis,
    taker: bool,
}

/// Market orders pay taker at their protection bound. A limit order is taker only when it would
/// cross the opposite best; an empty opposite side means maker.
fn pricing(
    order_type: OrderType,
    side: Side,
    price: u128,
    best_bid: Option<u128>,
    best_ask: Option<u128>,
    market: &Market,
) -> Result<Pricing> {
    match order_type {
        OrderType::Market => {
            let bound = match side {
                Side::Buy => {
                    let best = best_ask.ok_or(ExchangeError::MarketProtection)?;
                    price.min(buy_cap(best, market.max_slippage_bps, market.tick_size)?)
                }
                Side::Sell => {
                    let best = best_bid.ok_or(ExchangeError::MarketProtection)?;
                    price.max(sell_cap(best, market.max_slippage_bps, market.tick_size)?)
                }
            };
            Ok(Pricing {
                price: bound,
                basis: PreviewBasis::Protection,
                taker: true,
            })
        }
        OrderType::Limit => {
            let taker = match side {
                Side::Buy => best_ask.is_some_and(|ask| price >= ask),
                Side::Sell => best_bid.is_some_and(|bid| price <= bid),
            };
            Ok(Pricing {
                price,
                basis: PreviewBasis::Limit,
                taker,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market() -> Market {
        Market {
            id: "BASE/VND".to_string(),
            base_ticker: "BASE".to_string(),
            quote_ticker: "VND".to_string(),
            tick_size: 1,
            lot_size: 1,
            min_size: 1,
            maker_fee_bps: 0,
            taker_fee_bps: 0,
            max_slippage_bps: 500,
            venue_id: venue::id().to_string(),
            investor_scope: Default::default(),
            status: Default::default(),
            listing_notice_id: None,
        }
    }

    #[test]
    fn limit_crossing_the_book_is_taker() {
        let m = market();
        assert!(
            pricing(OrderType::Limit, Side::Buy, 100, None, Some(100), &m)
                .unwrap()
                .taker
        );
        assert!(
            !pricing(OrderType::Limit, Side::Buy, 99, None, Some(100), &m)
                .unwrap()
                .taker
        );
        assert!(
            pricing(OrderType::Limit, Side::Sell, 100, Some(100), None, &m)
                .unwrap()
                .taker
        );
        assert!(
            !pricing(OrderType::Limit, Side::Sell, 101, Some(100), None, &m)
                .unwrap()
                .taker
        );
    }

    #[test]
    fn empty_book_limit_is_maker() {
        let m = market();
        for side in [Side::Buy, Side::Sell] {
            let priced = pricing(OrderType::Limit, side, 100, None, None, &m).unwrap();
            assert_eq!(
                priced,
                Pricing {
                    price: 100,
                    basis: PreviewBasis::Limit,
                    taker: false
                }
            );
        }
    }

    #[test]
    fn market_order_uses_protection_bound() {
        let m = market();
        let buy = pricing(OrderType::Market, Side::Buy, 20_000, None, Some(10_000), &m).unwrap();
        assert_eq!(
            buy,
            Pricing {
                price: 10_500,
                basis: PreviewBasis::Protection,
                taker: true
            }
        );
        let sell = pricing(OrderType::Market, Side::Sell, 1, Some(10_000), None, &m).unwrap();
        assert_eq!(
            sell,
            Pricing {
                price: 9_500,
                basis: PreviewBasis::Protection,
                taker: true
            }
        );
        assert!(matches!(
            pricing(OrderType::Market, Side::Buy, 20_000, None, None, &m),
            Err(ExchangeError::MarketProtection)
        ));
    }
}
