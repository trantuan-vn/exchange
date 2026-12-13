//! Startup refusals for venue vn. These run before any socket is opened.

/// `Ok` when the process may connect. The error is a stable code, never a secret.
pub fn check(
    config_text: &str,
    venue_id: &str,
    remote_venue: Option<&str>,
    mirror_enabled: bool,
    signing_key_path: Option<&str>,
    worktree: &str,
) -> Result<(), &'static str> {
    for forbidden in ["ops_token", "ops_url", "database_url"] {
        if config_text.contains(forbidden) {
            return Err("CONFIG_FORBIDDEN");
        }
    }
    if let Some(path) = signing_key_path {
        if !path.is_empty() && path.starts_with(worktree) {
            return Err("KEY_IN_TREE");
        }
    }
    if mirror_enabled && venue_id == "vn" {
        return Err("MIRROR_FORBIDDEN");
    }
    if let Some(remote) = remote_venue {
        if remote == "vn" && venue_id != "vn" {
            return Err("VENUE_MISMATCH");
        }
        if venue_id == "vn" && remote != "vn" {
            return Err("VENUE_MISMATCH");
        }
    }
    Ok(())
}

/// Licensed-book bot gates. Runs before a socket. `internal` is always allowed.
pub fn book_check(
    venue_id: &str,
    regime: &str,
    mirror_enabled: bool,
    lmsr_enabled: bool,
    synthetic_enabled: bool,
    user_address_present: bool,
    liquidity_mode: Option<&str>,
) -> Result<(), &'static str> {
    if venue_id == "internal" || regime == "internal" {
        return Ok(());
    }
    if lmsr_enabled || synthetic_enabled {
        return Err("MIRROR_FORBIDDEN");
    }
    if mirror_enabled {
        if user_address_present {
            return Err("CONFIG_FORBIDDEN");
        }
        if liquidity_mode != Some("external_reference") {
            return Err("MIRROR_FORBIDDEN");
        }
    }
    Ok(())
}

/// The market quote must be the profile quote. The code names the book.
pub fn quote_ok(venue_quote: &str, market_quote: &str) -> Result<(), &'static str> {
    if venue_quote == market_quote {
        return Ok(());
    }
    if venue_quote == "VND" {
        Err("QUOTE_NOT_VND")
    } else {
        Err("QUOTE_NOT_PROFILE")
    }
}

/// Integer quotes around the last trade. Bid is omitted when it is not strictly under the book ask.
pub fn quotes(
    last: u128,
    spread_bps: u128,
    tick: u128,
    best_ask: Option<u128>,
) -> (Option<u128>, Option<u128>) {
    if last == 0 || tick == 0 || spread_bps >= 10_000 {
        return (None, None);
    }
    let bid = (last * (10_000 - spread_bps) / 10_000) / tick * tick;
    let ask_product = last * (10_000 + spread_bps);
    let ask = ask_product.div_ceil(10_000 * tick) * tick;
    let bid = if bid == 0 || best_ask.is_some_and(|ask_on_book| bid >= ask_on_book) {
        None
    } else {
        Some(bid)
    };
    let ask = if ask == 0 { None } else { Some(ask) };
    (bid, ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_spread_and_skip() {
        let (bid, ask) = quotes(1_000_000, 100, 1, None);
        assert_eq!(bid, Some(990_000));
        assert_eq!(ask, Some(1_010_000));
        let (bid, ask) = quotes(1_000_000, 100, 1, Some(990_000));
        assert_eq!(bid, None);
        assert_eq!(ask, Some(1_010_000));
    }

    #[test]
    fn vn_mirror_exits_before_connect() {
        let err = check(
            "orderbook_mirror.enabled = true\n",
            "vn",
            None,
            true,
            None,
            "/work",
        )
        .unwrap_err();
        assert_eq!(err, "MIRROR_FORBIDDEN");
    }

    #[test]
    fn foreign_book_refuses_house_mirror_and_lmsr() {
        let err = book_check(
            "intl",
            "licensed_foreign",
            true,
            false,
            false,
            false,
            Some("house_only"),
        )
        .unwrap_err();
        assert_eq!(err, "MIRROR_FORBIDDEN");
        let err = book_check(
            "intl",
            "licensed_foreign",
            true,
            false,
            false,
            true,
            Some("external_reference"),
        )
        .unwrap_err();
        assert_eq!(err, "CONFIG_FORBIDDEN");
        let err =
            book_check("intl", "licensed_foreign", false, true, false, false, None).unwrap_err();
        assert_eq!(err, "MIRROR_FORBIDDEN");
        assert!(book_check(
            "intl",
            "licensed_foreign",
            true,
            false,
            false,
            false,
            Some("external_reference")
        )
        .is_ok());
    }

    #[test]
    fn quote_code_follows_the_profile() {
        assert_eq!(quote_ok("VND", "USDC").unwrap_err(), "QUOTE_NOT_VND");
        assert_eq!(quote_ok("USDC", "VND").unwrap_err(), "QUOTE_NOT_PROFILE");
        assert!(quote_ok("USDC", "USDC").is_ok());
    }
}
