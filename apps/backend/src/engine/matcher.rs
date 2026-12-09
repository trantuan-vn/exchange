// matches orders using price-time priority

use crate::engine::orderbook::Orderbook;
use crate::models::domain::{Match, Order, Side};

pub struct Matcher;

impl Matcher {
    /// Match a taker order against the orderbook
    /// Returns a vector of matches (maker orders matched with taker order)
    /// Does NOT modify the orderbook - just reads it
    pub fn match_order(taker_order: &Order, orderbook: &Orderbook, limit: u128) -> Vec<Match> {
        let mut matches = Vec::new();
        let mut remaining_size = taker_order.size - taker_order.filled_size;

        // Iterate through price levels in order (BTreeMap is sorted)
        // For asks: ascending (lowest price first)
        // For bids: descending (highest price first) - need to reverse
        let level_iter: Box<dyn Iterator<Item = (&u128, &_)>> = match taker_order.side {
            Side::Buy => Box::new(orderbook.asks.iter()), // Lowest ask first
            Side::Sell => Box::new(orderbook.bids.iter().rev()), // Highest bid first
        };

        for (price, orders) in level_iter {
            if remaining_size == 0 {
                break;
            }

            // Check if this price level can match
            if !Self::price_allowed(taker_order.side, *price, limit) {
                break;
            }

            // Match against orders at this level (FIFO - time priority)
            for maker_order in orders {
                if remaining_size == 0 {
                    break;
                }

                // Skip self-trading: same account, or accounts sharing a beneficial owner
                if maker_order.related_to(taker_order) {
                    continue;
                }

                // Calculate match size (minimum of what's needed and what's available)
                let maker_remaining = maker_order.size - maker_order.filled_size;
                let match_size = remaining_size.min(maker_remaining);

                matches.push(Match {
                    maker_order: maker_order.clone(),
                    price: *price, // Match at maker's price (price-time priority)
                    size: match_size,
                });

                remaining_size -= match_size;
            }
        }

        matches
    }

    fn price_allowed(side: Side, maker_price: u128, limit: u128) -> bool {
        match side {
            Side::Buy => maker_price <= limit,
            Side::Sell => maker_price >= limit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::domain::{OrderStatus, OrderType};
    use chrono::Utc;
    use uuid::Uuid;

    fn order(side: Side, price: u128, size: u128, match_keys: Vec<Vec<u8>>) -> Order {
        Order {
            id: Uuid::new_v4(),
            account_id: Uuid::new_v4(),
            command_id: Uuid::new_v4(),
            market_id: "BASE/QUOTE".to_string(),
            price,
            size,
            side,
            order_type: OrderType::Limit,
            status: OrderStatus::Pending,
            filled_size: 0,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            quote_locked: 0,
            lock_price: price,
            match_keys,
        }
    }

    #[test]
    fn related_maker_is_skipped_and_the_next_level_fills() {
        let mut book = Orderbook::new("BASE/QUOTE".to_string());
        let related = order(Side::Sell, 100, 10, vec![b"owner-a".to_vec()]);
        let other = order(Side::Sell, 101, 10, vec![b"owner-b".to_vec()]);
        book.add_order(related.clone());
        book.add_order(other.clone());
        let taker = order(
            Side::Buy,
            101,
            10,
            vec![b"owner-c".to_vec(), b"owner-a".to_vec()],
        );

        let matches = Matcher::match_order(&taker, &book, 101);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].maker_order.id, other.id);
        assert_eq!(matches[0].price, 101);
    }

    #[test]
    fn unrelated_accounts_without_keys_still_match() {
        let mut book = Orderbook::new("BASE/QUOTE".to_string());
        let maker = order(Side::Sell, 100, 10, Vec::new());
        book.add_order(maker.clone());
        let taker = order(Side::Buy, 100, 10, Vec::new());

        let matches = Matcher::match_order(&taker, &book, 100);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].maker_order.id, maker.id);
    }
}
