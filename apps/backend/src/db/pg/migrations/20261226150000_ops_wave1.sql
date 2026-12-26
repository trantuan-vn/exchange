-- Spec 13 wave 1: ops routes, insert-only venue_risk_caps, staff write doors.

-- ============================================================================
-- venue_risk_caps: one overwritten row becomes insert-only history.
-- Effective row is the greatest effective_at that does not exceed the instant.
-- ============================================================================

ALTER TABLE venue_risk_caps
    ADD COLUMN id UUID,
    ADD COLUMN effective_at TIMESTAMPTZ,
    ADD COLUMN actor_a UUID REFERENCES staff_members (id),
    ADD COLUMN actor_b UUID REFERENCES staff_members (id),
    ADD COLUMN reason TEXT;

UPDATE venue_risk_caps
SET id = gen_random_uuid(),
    effective_at = TIMESTAMPTZ '2000-01-01 00:00:00+00'
WHERE id IS NULL;

ALTER TABLE venue_risk_caps
    ALTER COLUMN id SET NOT NULL,
    ALTER COLUMN id SET DEFAULT gen_random_uuid(),
    ALTER COLUMN effective_at SET NOT NULL;

ALTER TABLE venue_risk_caps DROP CONSTRAINT venue_risk_caps_pkey;
ALTER TABLE venue_risk_caps ADD PRIMARY KEY (id);
ALTER TABLE venue_risk_caps ADD CONSTRAINT venue_risk_caps_venue_effective UNIQUE (venue_id, effective_at);
ALTER TABLE venue_risk_caps ADD CONSTRAINT venue_risk_caps_actors
    CHECK (actor_b IS NULL OR actor_a IS DISTINCT FROM actor_b);

CREATE INDEX venue_risk_caps_effective
    ON venue_risk_caps (venue_id, effective_at DESC);

CREATE OR REPLACE FUNCTION venue_risk_caps_effective(p_venue TEXT, p_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP)
RETURNS venue_risk_caps
LANGUAGE sql
STABLE
AS $$
    SELECT *
    FROM venue_risk_caps
    WHERE venue_id = p_venue AND effective_at <= p_at
    ORDER BY effective_at DESC
    LIMIT 1;
$$;

-- ============================================================================
-- account_risk_limits: insert-only history so staff can tighten or loosen.
-- ============================================================================

ALTER TABLE account_risk_limits
    ADD COLUMN id UUID,
    ADD COLUMN effective_at TIMESTAMPTZ,
    ADD COLUMN created_by UUID REFERENCES staff_members (id),
    ADD COLUMN actor_b UUID REFERENCES staff_members (id),
    ADD COLUMN reason TEXT;

UPDATE account_risk_limits
SET id = gen_random_uuid(),
    effective_at = COALESCE(updated_at, CURRENT_TIMESTAMP)
WHERE id IS NULL;

ALTER TABLE account_risk_limits
    ALTER COLUMN id SET NOT NULL,
    ALTER COLUMN id SET DEFAULT gen_random_uuid(),
    ALTER COLUMN effective_at SET NOT NULL,
    ALTER COLUMN effective_at SET DEFAULT CURRENT_TIMESTAMP;

ALTER TABLE account_risk_limits DROP CONSTRAINT account_risk_limits_pkey;
ALTER TABLE account_risk_limits ADD PRIMARY KEY (id);
CREATE INDEX account_risk_limits_effective
    ON account_risk_limits (account_id, effective_at DESC);

-- ============================================================================
-- Market tick / lot / min size history. Open orders stay as they were placed.
-- ============================================================================

CREATE TABLE market_param_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    market_id TEXT NOT NULL REFERENCES markets (id),
    tick_size NUMERIC(39, 0) NOT NULL CHECK (tick_size > 0),
    lot_size NUMERIC(39, 0) NOT NULL CHECK (lot_size > 0),
    min_size NUMERIC(39, 0) NOT NULL CHECK (min_size > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    actor_a UUID REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    reason TEXT,
    UNIQUE (market_id, effective_at),
    CHECK (actor_b IS NULL OR actor_a IS DISTINCT FROM actor_b)
);

INSERT INTO market_param_events (market_id, tick_size, lot_size, min_size, effective_at)
SELECT id, tick_size, lot_size, min_size, TIMESTAMPTZ '2000-01-01 00:00:00+00'
FROM markets;

-- ============================================================================
-- Helpers
-- ============================================================================

CREATE OR REPLACE FUNCTION ops_reason_ok(p_reason TEXT)
RETURNS VOID
LANGUAGE plpgsql
AS $$
BEGIN
    IF p_reason IS NULL OR length(p_reason) = 0 OR length(p_reason) > 200 OR p_reason ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
END;
$$;

CREATE OR REPLACE FUNCTION ops_effective_at(p_at TIMESTAMPTZ)
RETURNS TIMESTAMPTZ
LANGUAGE plpgsql
AS $$
DECLARE
    v_at TIMESTAMPTZ;
BEGIN
    v_at := COALESCE(p_at, CURRENT_TIMESTAMP);
    IF v_at < CURRENT_TIMESTAMP THEN
        RAISE EXCEPTION 'EFFECTIVE_IN_PAST';
    END IF;
    RETURN v_at;
END;
$$;

CREATE OR REPLACE FUNCTION staff_disable(
    p_staff UUID,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_staff staff_members%ROWTYPE;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    SELECT * INTO v_staff FROM staff_members WHERE id = p_staff;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_staff.is_system OR p_staff = p_actor_a OR p_staff = p_actor_b THEN
        RAISE EXCEPTION 'STAFF_DISABLED';
    END IF;
    IF v_staff.disabled_at IS NOT NULL THEN
        RAISE EXCEPTION 'STAFF_DISABLED';
    END IF;
    PERFORM assert_staff(p_actor_a, v_staff.venue_id, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, v_staff.venue_id, 'legal', NULL);
    UPDATE staff_members SET disabled_at = CURRENT_TIMESTAMP WHERE id = p_staff;
    DELETE FROM staff_sessions WHERE staff_id = p_staff;
    PERFORM audit_staff(p_actor_a, 'staff_disable', jsonb_build_object(
        'staff_id', p_staff, 'actor_b', p_actor_b, 'reason', p_reason
    ));
END;
$$;

CREATE OR REPLACE FUNCTION staff_set_subject_ops(
    p_staff UUID,
    p_account UUID,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    PERFORM ops_reason_ok(p_reason);
    PERFORM staff_set_subject(p_staff, p_account, p_actor_a, p_actor_b);
    PERFORM audit_staff(p_actor_a, 'staff_subject', jsonb_build_object(
        'staff_id', p_staff, 'account_id', p_account, 'actor_b', p_actor_b, 'reason', p_reason
    ));
END;
$$;

CREATE OR REPLACE FUNCTION surveillance_parameters_insert(
    p_venue TEXT,
    p_enabled BOOLEAN,
    p_wash INT,
    p_cancel_window INT,
    p_cancel_min INT,
    p_cancel_ratio INT,
    p_cancel_move INT,
    p_push_window INT,
    p_push_min INT,
    p_push_max NUMERIC,
    p_push_band INT,
    p_risky INT,
    p_shared_window INT,
    p_shared_min INT,
    p_pass_window INT,
    p_pass_near INT,
    p_scan INT,
    p_house_share INT,
    p_house_window INT,
    p_effective TIMESTAMPTZ,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_at TIMESTAMPTZ;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'compliance', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'compliance', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO surveillance_parameters (
        venue_id, enabled, wash_window_seconds, cancel_window_seconds, cancel_min_count,
        cancel_ratio_bps, cancel_move_bps, push_window_seconds, push_min_prints,
        push_max_print_quote, push_band_bps, risky_window_seconds, shared_window_seconds,
        shared_min_accounts, pass_window_seconds, pass_near_bps, scan_interval_seconds,
        house_share_bps, house_window_seconds, effective_at
    ) VALUES (
        p_venue, p_enabled, p_wash, p_cancel_window, p_cancel_min, p_cancel_ratio, p_cancel_move,
        p_push_window, p_push_min, p_push_max, p_push_band, p_risky, p_shared_window, p_shared_min,
        p_pass_window, p_pass_near, p_scan, p_house_share, p_house_window, v_at
    ) RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'surveillance_parameters', jsonb_build_object(
        'id', v_id, 'actor_b', p_actor_b, 'reason', p_reason, 'effective_at', v_at
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION complaint_parameters_insert(
    p_venue TEXT,
    p_deadline INT,
    p_effective TIMESTAMPTZ,
    p_actor UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_at TIMESTAMPTZ;
BEGIN
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor, p_venue, 'legal', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO complaint_parameters (venue_id, deadline_days, effective_at)
    VALUES (p_venue, p_deadline, v_at)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor, 'complaint_parameters', jsonb_build_object(
        'id', v_id, 'reason', p_reason, 'effective_at', v_at
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION tax_parameters_insert(
    p_venue TEXT,
    p_bps INT,
    p_rounding TEXT,
    p_effective TIMESTAMPTZ,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_at TIMESTAMPTZ;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'legal', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO tax_parameters (venue_id, withholding_bps, rounding, effective_at)
    VALUES (p_venue, p_bps, p_rounding, v_at)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'tax_parameters', jsonb_build_object(
        'id', v_id, 'actor_b', p_actor_b, 'reason', p_reason, 'effective_at', v_at
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION compliance_parameters_insert(
    p_venue TEXT,
    p_cents INT,
    p_effective TIMESTAMPTZ,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_at TIMESTAMPTZ;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'compliance', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'compliance', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO compliance_parameters (venue_id, travel_rule_usd_cents, effective_at)
    VALUES (p_venue, p_cents, v_at)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'compliance_parameters', jsonb_build_object(
        'id', v_id, 'actor_b', p_actor_b, 'reason', p_reason, 'effective_at', v_at
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION venue_risk_caps_insert(
    p_venue TEXT,
    p_max_order NUMERIC,
    p_max_open INT,
    p_per_minute INT,
    p_daily_loss NUMERIC,
    p_band INT,
    p_api_read INT,
    p_api_trade INT,
    p_effective TIMESTAMPTZ,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_at TIMESTAMPTZ;
    v_prev venue_risk_caps%ROWTYPE;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
    v_at := ops_effective_at(p_effective);
    v_prev := venue_risk_caps_effective(p_venue, CURRENT_TIMESTAMP);
    IF v_prev.id IS NULL THEN
        RAISE EXCEPTION 'RISK_CAP_MISSING';
    END IF;
    INSERT INTO venue_risk_caps (
        venue_id, max_order_quote, max_open_orders, max_orders_per_minute,
        max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s,
        user_bots_enabled, effective_at, actor_a, actor_b, reason
    ) VALUES (
        p_venue, p_max_order, p_max_open, p_per_minute, p_daily_loss, p_band,
        p_api_read, p_api_trade, v_prev.user_bots_enabled, v_at, p_actor_a, p_actor_b, p_reason
    ) RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'venue_risk_caps', jsonb_build_object(
        'id', v_id, 'actor_b', p_actor_b, 'reason', p_reason, 'effective_at', v_at
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION circuit_breakers_insert(
    p_market TEXT,
    p_band INT,
    p_window INT,
    p_effective TIMESTAMPTZ,
    p_actor UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
    v_id UUID;
    v_at TIMESTAMPTZ;
BEGIN
    PERFORM ops_reason_ok(p_reason);
    SELECT venue_id INTO v_venue FROM markets WHERE id = p_market;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor, v_venue, 'market', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO circuit_breakers (market_id, band_bps, window_seconds, effective_at, created_by)
    VALUES (p_market, p_band, p_window, v_at, p_actor)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor, 'circuit_breakers', jsonb_build_object(
        'id', v_id, 'market_id', p_market, 'reason', p_reason, 'effective_at', v_at
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION user_bots_set(
    p_venue TEXT,
    p_enabled BOOLEAN,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_prev venue_risk_caps%ROWTYPE;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
    v_prev := venue_risk_caps_effective(p_venue, CURRENT_TIMESTAMP);
    IF v_prev.id IS NULL THEN
        RAISE EXCEPTION 'RISK_CAP_MISSING';
    END IF;
    UPDATE venue_controls SET user_bots_enabled = p_enabled WHERE venue_id = p_venue;
    INSERT INTO venue_risk_caps (
        venue_id, max_order_quote, max_open_orders, max_orders_per_minute,
        max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s,
        user_bots_enabled, effective_at, actor_a, actor_b, reason
    ) VALUES (
        p_venue, v_prev.max_order_quote, v_prev.max_open_orders, v_prev.max_orders_per_minute,
        v_prev.max_daily_loss_quote, v_prev.price_band_bps, v_prev.api_read_per_10s,
        v_prev.api_trade_per_10s, p_enabled, CURRENT_TIMESTAMP, p_actor_a, p_actor_b, p_reason
    );
    PERFORM audit_staff(p_actor_a, 'user_bots_enabled', jsonb_build_object(
        'enabled', p_enabled, 'reason', p_reason, 'actor_b', p_actor_b
    ));
END;
$$;

CREATE OR REPLACE FUNCTION asset_policy_insert_pair(
    p_venue TEXT,
    p_token TEXT,
    p_confirm_credit INT,
    p_confirm_final INT,
    p_dust NUMERIC,
    p_min_withdrawal NUMERIC,
    p_gas NUMERIC,
    p_hot_tx NUMERIC,
    p_hot_daily NUMERIC,
    p_warm_tx NUMERIC,
    p_warm_daily NUMERIC,
    p_account_tx NUMERIC,
    p_account_daily NUMERIC,
    p_tolerance NUMERIC,
    p_max_age INT,
    p_memo BOOLEAN,
    p_pattern TEXT,
    p_min_sources INT,
    p_announced TIMESTAMPTZ,
    p_effective TIMESTAMPTZ,
    p_opening BOOLEAN,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_effective TIMESTAMPTZ;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    IF NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_token) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_opening THEN
        v_effective := COALESCE(p_effective, CURRENT_TIMESTAMP);
    ELSE
        v_effective := ops_effective_at(p_effective);
    END IF;
    INSERT INTO asset_policies (
        venue_id, token_ticker, confirmations_credit, confirmations_final, dust_atoms,
        min_withdrawal_atoms, gas_atoms, hot_per_tx, hot_daily, warm_per_tx, warm_daily,
        account_per_tx, account_daily, recon_tolerance_atoms, recon_max_age_seconds,
        requires_memo, address_pattern, min_sources, announced_at, effective_at, opening, created_by
    ) VALUES (
        p_venue, p_token, p_confirm_credit, p_confirm_final, p_dust, p_min_withdrawal, p_gas,
        p_hot_tx, p_hot_daily, p_warm_tx, p_warm_daily, p_account_tx, p_account_daily,
        COALESCE(p_tolerance, 0), COALESCE(p_max_age, 3600), COALESCE(p_memo, FALSE), p_pattern,
        COALESCE(p_min_sources, 2), COALESCE(p_announced, CURRENT_TIMESTAMP), v_effective,
        COALESCE(p_opening, FALSE), p_actor_a
    ) RETURNING id INTO v_id;
    INSERT INTO asset_controls (venue_id, token_ticker, withdrawals_enabled, credits_enabled)
    VALUES (p_venue, p_token, FALSE, FALSE)
    ON CONFLICT (venue_id, token_ticker) DO NOTHING;
    PERFORM audit_staff(p_actor_a, 'asset_policies', jsonb_build_object(
        'id', v_id, 'token', p_token, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION token_create_ops(
    p_venue TEXT,
    p_ticker TEXT,
    p_decimals INT,
    p_name TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS TEXT
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
    IF p_ticker IS NULL OR p_ticker !~ '^[A-Z0-9]{2,16}$' OR p_decimals IS NULL
       OR p_decimals < 0 OR p_decimals > 18 OR p_name IS NULL OR length(p_name) = 0 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF EXISTS (SELECT 1 FROM tokens WHERE ticker = p_ticker) THEN
        RAISE EXCEPTION 'ASSET_EXISTS';
    END IF;
    INSERT INTO tokens (ticker, decimals, name) VALUES (p_ticker, p_decimals, p_name);
    PERFORM audit_staff(p_actor_a, 'token_create', jsonb_build_object(
        'ticker', p_ticker, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN p_ticker;
END;
$$;

CREATE OR REPLACE FUNCTION market_create_ops(
    p_venue TEXT,
    p_base TEXT,
    p_quote TEXT,
    p_tick NUMERIC,
    p_lot NUMERIC,
    p_min NUMERIC,
    p_scope TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS TEXT
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id TEXT;
    v_quote TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
    IF p_venue = 'vn' THEN
        v_quote := 'VND';
        IF p_quote IS NOT NULL AND p_quote <> 'VND' THEN
            RAISE EXCEPTION 'QUOTE_NOT_VND';
        END IF;
    ELSE
        v_quote := COALESCE(p_quote, 'VND');
    END IF;
    IF NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_base)
       OR NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = v_quote) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_id := p_base || '/' || v_quote;
    IF EXISTS (SELECT 1 FROM markets WHERE id = v_id) THEN
        RAISE EXCEPTION 'MARKET_EXISTS';
    END IF;
    INSERT INTO markets (
        id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
        maker_fee_bps, taker_fee_bps, max_slippage_bps, venue_id, investor_scope, status
    ) VALUES (
        v_id, p_base, v_quote, p_tick, p_lot, p_min, 0, 0, 500, p_venue,
        COALESCE(p_scope, 'any_verified')::investor_scope, 'pending_notice'
    );
    INSERT INTO market_param_events (market_id, tick_size, lot_size, min_size, effective_at, actor_a, actor_b, reason)
    VALUES (v_id, p_tick, p_lot, p_min, CURRENT_TIMESTAMP, p_actor_a, p_actor_b, p_reason);
    PERFORM audit_staff(p_actor_a, 'market_create', jsonb_build_object(
        'market_id', v_id, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION market_params_insert(
    p_market TEXT,
    p_tick NUMERIC,
    p_lot NUMERIC,
    p_min NUMERIC,
    p_effective TIMESTAMPTZ,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
    v_id UUID;
    v_at TIMESTAMPTZ;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    SELECT venue_id INTO v_venue FROM markets WHERE id = p_market;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor_a, v_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, v_venue, 'market', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO market_param_events (
        market_id, tick_size, lot_size, min_size, effective_at, actor_a, actor_b, reason
    ) VALUES (p_market, p_tick, p_lot, p_min, v_at, p_actor_a, p_actor_b, p_reason)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'market_params', jsonb_build_object(
        'id', v_id, 'market_id', p_market, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION account_risk_limits_insert(
    p_account UUID,
    p_max_order NUMERIC,
    p_max_open INT,
    p_per_minute INT,
    p_daily_loss NUMERIC,
    p_band INT,
    p_api_read INT,
    p_api_trade INT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
    v_id UUID;
    v_caps venue_risk_caps%ROWTYPE;
    v_prev account_risk_limits%ROWTYPE;
    v_loosen BOOLEAN := FALSE;
    v_role staff_role;
BEGIN
    PERFORM ops_reason_ok(p_reason);
    SELECT venue_id INTO v_venue FROM accounts WHERE id = p_account;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF staff_has_role(p_actor_a, 'compliance') THEN
        v_role := 'compliance';
    ELSIF staff_has_role(p_actor_a, 'market') THEN
        v_role := 'market';
    ELSE
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    PERFORM assert_staff(p_actor_a, v_venue, v_role, p_account);
    v_caps := venue_risk_caps_effective(v_venue, CURRENT_TIMESTAMP);
    IF v_caps.id IS NULL THEN
        RAISE EXCEPTION 'RISK_CAP_MISSING';
    END IF;
    IF (p_max_order IS NOT NULL AND p_max_order > v_caps.max_order_quote)
       OR (p_max_open IS NOT NULL AND p_max_open > v_caps.max_open_orders)
       OR (p_per_minute IS NOT NULL AND p_per_minute > v_caps.max_orders_per_minute)
       OR (p_daily_loss IS NOT NULL AND p_daily_loss > v_caps.max_daily_loss_quote)
       OR (p_band IS NOT NULL AND p_band > v_caps.price_band_bps)
       OR (p_api_read IS NOT NULL AND p_api_read > v_caps.api_read_per_10s)
       OR (p_api_trade IS NOT NULL AND p_api_trade > v_caps.api_trade_per_10s) THEN
        RAISE EXCEPTION 'RISK_CAP_LOOSEN';
    END IF;
    SELECT * INTO v_prev
    FROM account_risk_limits
    WHERE account_id = p_account AND effective_at <= CURRENT_TIMESTAMP
    ORDER BY effective_at DESC
    LIMIT 1;
    IF FOUND THEN
        v_loosen :=
            (p_max_order IS NULL AND v_prev.max_order_quote IS NOT NULL)
            OR (p_max_order IS NOT NULL AND v_prev.max_order_quote IS NOT NULL AND p_max_order > v_prev.max_order_quote)
            OR (p_max_open IS NULL AND v_prev.max_open_orders IS NOT NULL)
            OR (p_max_open IS NOT NULL AND v_prev.max_open_orders IS NOT NULL AND p_max_open > v_prev.max_open_orders)
            OR (p_per_minute IS NULL AND v_prev.max_orders_per_minute IS NOT NULL)
            OR (p_per_minute IS NOT NULL AND v_prev.max_orders_per_minute IS NOT NULL AND p_per_minute > v_prev.max_orders_per_minute)
            OR (p_daily_loss IS NULL AND v_prev.max_daily_loss_quote IS NOT NULL)
            OR (p_daily_loss IS NOT NULL AND v_prev.max_daily_loss_quote IS NOT NULL AND p_daily_loss > v_prev.max_daily_loss_quote)
            OR (p_band IS NULL AND v_prev.price_band_bps IS NOT NULL)
            OR (p_band IS NOT NULL AND v_prev.price_band_bps IS NOT NULL AND p_band > v_prev.price_band_bps)
            OR (p_api_read IS NULL AND v_prev.api_read_per_10s IS NOT NULL)
            OR (p_api_read IS NOT NULL AND v_prev.api_read_per_10s IS NOT NULL AND p_api_read > v_prev.api_read_per_10s)
            OR (p_api_trade IS NULL AND v_prev.api_trade_per_10s IS NOT NULL)
            OR (p_api_trade IS NOT NULL AND v_prev.api_trade_per_10s IS NOT NULL AND p_api_trade > v_prev.api_trade_per_10s);
    END IF;
    IF v_loosen THEN
        IF p_actor_b IS NULL THEN
            RAISE EXCEPTION 'RISK_CAP_LOOSEN';
        END IF;
        IF p_actor_a = p_actor_b THEN
            RAISE EXCEPTION 'SELF_APPROVAL';
        END IF;
        PERFORM assert_staff(p_actor_b, v_venue, v_role, p_account);
    END IF;
    INSERT INTO account_risk_limits (
        account_id, max_order_quote, max_open_orders, max_orders_per_minute,
        max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s,
        updated_at, effective_at, created_by, actor_b, reason
    ) VALUES (
        p_account, p_max_order, p_max_open, p_per_minute, p_daily_loss, p_band,
        p_api_read, p_api_trade, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, p_actor_a, p_actor_b, p_reason
    ) RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'account_risk_limits', jsonb_build_object(
        'id', v_id, 'account_id', p_account, 'actor_b', p_actor_b, 'reason', p_reason, 'loosen', v_loosen
    ));
    RETURN v_id;
END;
$$;

-- Foreign venue copy must insert a history row, not conflict on venue_id.
CREATE OR REPLACE FUNCTION venue_seal(
    p_target TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_quote_ticker TEXT,
    p_quote_kind quote_kind,
    p_quote_decimals INT,
    p_data_region TEXT,
    p_retention INT
) RETURNS JSONB
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_other TEXT;
    v_decimals INT;
    v_caps venue_risk_caps%ROWTYPE;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM staff_members WHERE id = p_actor_a AND venue_id = p_target AND NOT is_system
    ) OR NOT EXISTS (
        SELECT 1 FROM staff_members WHERE id = p_actor_b AND venue_id = p_target AND NOT is_system
    ) THEN
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    IF p_target = 'vn' THEN
        IF p_quote_ticker IS NOT NULL OR p_quote_kind IS NOT NULL OR p_quote_decimals IS NOT NULL
           OR p_data_region IS NOT NULL OR p_retention IS NOT NULL THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF EXISTS (SELECT 1 FROM venues WHERE id = 'vn' AND sealed_at IS NOT NULL) THEN
            RETURN jsonb_build_object('venue_id', 'vn', 'sealed', TRUE);
        END IF;
        FOR v_other IN SELECT id FROM venues WHERE id <> 'vn' LOOP
            PERFORM venue_drop_if_clean(v_other);
        END LOOP;
        UPDATE venues SET sealed_at = CURRENT_TIMESTAMP WHERE id = 'vn' AND sealed_at IS NULL;
        RETURN jsonb_build_object('venue_id', 'vn', 'sealed', TRUE);
    END IF;
    IF p_target IS NULL OR p_target !~ '^[a-z][a-z0-9_]{1,15}$'
       OR p_target IN ('internal', 'vn', 'null', 'test') THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF EXISTS (SELECT 1 FROM venues WHERE sealed_at IS NOT NULL) THEN
        IF EXISTS (SELECT 1 FROM venues WHERE id = p_target AND sealed_at IS NOT NULL)
           AND (SELECT COUNT(*) FROM venues) = 1 THEN
            RETURN jsonb_build_object('venue_id', p_target, 'sealed', TRUE);
        END IF;
        RAISE EXCEPTION 'VENUE_DIRTY';
    END IF;
    SELECT decimals INTO v_decimals FROM tokens WHERE ticker = p_quote_ticker;
    IF v_decimals IS NULL OR v_decimals IS DISTINCT FROM p_quote_decimals
       OR p_quote_decimals IS NULL OR p_quote_decimals < 0 OR p_quote_decimals > 18
       OR p_quote_kind IS NULL
       OR p_data_region IS NULL OR char_length(p_data_region) < 2 OR char_length(p_data_region) > 32
       OR p_retention IS NULL OR p_retention < 1 OR p_retention > 100 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO venues (id) VALUES (p_target) ON CONFLICT (id) DO NOTHING;
    UPDATE venues
    SET regime = 'licensed_foreign',
        quote_ticker = p_quote_ticker,
        quote_kind = p_quote_kind,
        quote_decimals = p_quote_decimals,
        data_region = p_data_region,
        retention_years = p_retention
    WHERE id = p_target;
    INSERT INTO venue_controls (venue_id, trading_halted, issuance_enabled, house_enabled)
    VALUES (p_target, FALSE, FALSE, FALSE)
    ON CONFLICT (venue_id) DO NOTHING;
    IF NOT EXISTS (SELECT 1 FROM venue_risk_caps WHERE venue_id = p_target) THEN
        v_caps := venue_risk_caps_effective('internal', CURRENT_TIMESTAMP);
        INSERT INTO venue_risk_caps (
            venue_id, max_order_quote, max_open_orders, max_orders_per_minute,
            max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s,
            user_bots_enabled, effective_at
        ) VALUES (
            p_target, v_caps.max_order_quote, v_caps.max_open_orders, v_caps.max_orders_per_minute,
            v_caps.max_daily_loss_quote, v_caps.price_band_bps, v_caps.api_read_per_10s,
            v_caps.api_trade_per_10s, COALESCE(v_caps.user_bots_enabled, FALSE),
            TIMESTAMPTZ '2000-01-01 00:00:00+00'
        );
    END IF;
    INSERT INTO kyc_requirements (venue_id, party_kind, required_fields, required_documents)
    VALUES
        (p_target, 'foreign_individual',
         ARRAY['full_name', 'date_of_birth', 'nationality', 'address', 'passport_number'],
         ARRAY['passport']),
        (p_target, 'foreign_organization',
         ARRAY['legal_name', 'registration_number', 'address', 'representative_name', 'representative_id'],
         ARRAY['registration', 'resolution'])
    ON CONFLICT (venue_id, party_kind) DO NOTHING;
    FOR v_other IN SELECT id FROM venues WHERE id <> p_target LOOP
        PERFORM venue_drop_if_clean(v_other);
    END LOOP;
    UPDATE venues SET sealed_at = CURRENT_TIMESTAMP WHERE id = p_target AND sealed_at IS NULL;
    RETURN jsonb_build_object('venue_id', p_target, 'sealed', TRUE);
END;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_ops') THEN
        GRANT SELECT ON venue_risk_caps, account_risk_limits, market_param_events,
            tax_parameters, complaint_parameters, surveillance_parameters, compliance_parameters,
            circuit_breakers, market_risk, asset_policies, house_limits, asset_controls,
            tokens, markets, accounts, staff_members, staff_role_events, audit_log, surveillance_alerts,
            surveillance_dispositions, complaints, complaint_events, withdrawal_requests,
            address_screenings, listing_notices, listing_filings, disclosures, incidents,
            incident_events, fee_schedules, fee_proposals, pool_positions, venue_controls,
            parties, kyc_applications, screening_results, account_status_events, orders,
            market_status_events, balance_projections, reconciliations, go_live_events,
            regulatory_filings
            TO exchange_ops;
        GRANT EXECUTE ON FUNCTION
            staff_disable(UUID, UUID, UUID, TEXT),
            staff_set_subject_ops(UUID, UUID, UUID, UUID, TEXT),
            staff_set_subject(UUID, UUID, UUID, UUID),
            surveillance_parameters_insert(TEXT, BOOLEAN, INT, INT, INT, INT, INT, INT, INT, NUMERIC, INT, INT, INT, INT, INT, INT, INT, INT, INT, TIMESTAMPTZ, UUID, UUID, TEXT),
            complaint_parameters_insert(TEXT, INT, TIMESTAMPTZ, UUID, TEXT),
            tax_parameters_insert(TEXT, INT, TEXT, TIMESTAMPTZ, UUID, UUID, TEXT),
            compliance_parameters_insert(TEXT, INT, TIMESTAMPTZ, UUID, UUID, TEXT),
            venue_risk_caps_insert(TEXT, NUMERIC, INT, INT, NUMERIC, INT, INT, INT, TIMESTAMPTZ, UUID, UUID, TEXT),
            circuit_breakers_insert(TEXT, INT, INT, TIMESTAMPTZ, UUID, TEXT),
            market_risk_insert(TEXT, INT, TIMESTAMPTZ, UUID),
            house_limits_insert(TEXT, TEXT, INT, NUMERIC, TIMESTAMPTZ, UUID, UUID),
            user_bots_set(TEXT, BOOLEAN, UUID, UUID, TEXT),
            asset_policy_insert_pair(TEXT, TEXT, INT, INT, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, INT, BOOLEAN, TEXT, INT, TIMESTAMPTZ, TIMESTAMPTZ, BOOLEAN, UUID, UUID, TEXT),
            token_create_ops(TEXT, TEXT, INT, TEXT, UUID, UUID, TEXT),
            market_create_ops(TEXT, TEXT, TEXT, NUMERIC, NUMERIC, NUMERIC, TEXT, UUID, UUID, TEXT),
            market_params_insert(TEXT, NUMERIC, NUMERIC, NUMERIC, TIMESTAMPTZ, UUID, UUID, TEXT),
            account_risk_limits_insert(UUID, NUMERIC, INT, INT, NUMERIC, INT, INT, INT, UUID, UUID, TEXT)
            TO exchange_ops;
        REVOKE UPDATE, DELETE ON venue_risk_caps, account_risk_limits, market_param_events
            FROM exchange_ops, exchange_app;
        REVOKE INSERT ON venue_risk_caps FROM exchange_ops, exchange_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'replica_reader') THEN
        GRANT SELECT ON market_param_events TO replica_reader;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT SELECT ON venue_risk_caps, account_risk_limits, market_param_events TO exchange_app;
        GRANT INSERT ON account_risk_limits TO exchange_app;
        REVOKE UPDATE ON venue_risk_caps FROM exchange_app;
        REVOKE UPDATE (user_bots_enabled) ON venue_risk_caps FROM exchange_app;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping ops wave 1 grants';
END $$;
