-- Two-person actions need two staff sessions. Seat 1 records the request.
-- Seat 2 is the confirming session. One session cannot fill both seats.

CREATE TABLE staff_dual_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL,
    target_key TEXT NOT NULL,
    payload JSONB NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    role TEXT NOT NULL,
    peer_role TEXT NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    status TEXT NOT NULL CHECK (status IN ('awaiting_second', 'posted')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    posted_at TIMESTAMPTZ,
    CHECK (actor_b IS NULL OR actor_a <> actor_b)
);

CREATE UNIQUE INDEX staff_dual_one_open
    ON staff_dual_requests (venue_id, kind, target_key)
    WHERE status = 'awaiting_second';

CREATE INDEX staff_dual_lookup
    ON staff_dual_requests (venue_id, kind, target_key, created_at DESC);

DO $$
DECLARE
    v_role TEXT;
BEGIN
    FOREACH v_role IN ARRAY ARRAY['exchange_app', 'exchange_ops'] LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = v_role) THEN
            EXECUTE format('GRANT SELECT, INSERT, UPDATE ON staff_dual_requests TO %I', v_role);
        END IF;
    END LOOP;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping dual seat grants';
END $$;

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
            RAISE EXCEPTION 'APPROVAL_NEEDS_SECOND';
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
