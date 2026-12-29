-- Staff doors to finish chain custody: sources, operating addresses, enable.
-- Policy insert must not pre-create disabled asset_controls; enable_custody writes the first row.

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
    PERFORM audit_staff(p_actor_a, 'asset_policies', jsonb_build_object(
        'id', v_id, 'token', p_token, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION enable_custody(p_venue_id TEXT, p_token TEXT, p_actor UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_staff staff_members%ROWTYPE;
    v_policy asset_policies%ROWTYPE;
    v_controls asset_controls%ROWTYPE;
    v_sources INT;
BEGIN
    SELECT * INTO v_staff FROM staff_members WHERE id = p_actor;
    IF NOT FOUND OR v_staff.venue_id <> p_venue_id OR v_staff.is_system THEN
        RAISE EXCEPTION 'FORBIDDEN';
    END IF;
    SELECT * INTO v_policy
    FROM asset_policies
    WHERE venue_id = p_venue_id AND token_ticker = p_token AND effective_at <= CURRENT_TIMESTAMP
    ORDER BY effective_at DESC
    LIMIT 1;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'CUSTODY_DISABLED';
    END IF;
    SELECT COUNT(*) INTO v_sources
    FROM chain_sources
    WHERE venue_id = p_venue_id AND token_ticker = p_token;
    IF v_sources < v_policy.min_sources
        OR NOT EXISTS (
            SELECT 1 FROM custody_addresses
            WHERE venue_id = p_venue_id AND token_ticker = p_token AND tier = 'hot'
              AND account_id IS NULL AND active
        )
        OR NOT EXISTS (
            SELECT 1 FROM custody_addresses
            WHERE venue_id = p_venue_id AND token_ticker = p_token AND tier = 'cold' AND active
        )
        OR NOT EXISTS (
            SELECT 1 FROM custody_addresses
            WHERE venue_id = p_venue_id AND token_ticker = p_token AND tier = 'treasury' AND active
        ) THEN
        RAISE EXCEPTION 'CUSTODY_INCOMPLETE';
    END IF;
    SELECT * INTO v_controls
    FROM asset_controls
    WHERE venue_id = p_venue_id AND token_ticker = p_token
    FOR UPDATE;
    IF FOUND THEN
        IF v_controls.withdrawals_enabled AND v_controls.credits_enabled THEN
            RETURN;
        END IF;
        -- Older policy inserts wrote a closed controls row and no halt. That is not a recon halt.
        IF NOT v_controls.withdrawals_enabled
            AND NOT v_controls.credits_enabled
            AND NOT EXISTS (
                SELECT 1 FROM halt_events
                WHERE venue_id = p_venue_id AND token_ticker = p_token
            ) THEN
            UPDATE asset_controls
            SET withdrawals_enabled = TRUE, credits_enabled = TRUE
            WHERE venue_id = p_venue_id AND token_ticker = p_token;
            INSERT INTO halt_events (venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id)
            VALUES (p_venue_id, p_token, TRUE, TRUE, 'custody_enabled', p_actor);
            RETURN;
        END IF;
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    INSERT INTO asset_controls (venue_id, token_ticker, withdrawals_enabled, credits_enabled)
    VALUES (p_venue_id, p_token, TRUE, TRUE);
    INSERT INTO halt_events (venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id)
    VALUES (p_venue_id, p_token, TRUE, TRUE, 'custody_enabled', p_actor);
END;
$$;

CREATE OR REPLACE FUNCTION chain_source_insert_ops(
    p_venue TEXT,
    p_token TEXT,
    p_name TEXT,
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
    v_name TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    IF p_token IS NULL OR p_token = 'VND' OR NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_token) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_name := btrim(COALESCE(p_name, ''));
    IF v_name = '' OR length(v_name) > 64 OR v_name !~ '^[A-Za-z0-9._-]+$' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO chain_sources (venue_id, token_ticker, name)
    VALUES (p_venue, p_token, v_name)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'chain_source_insert', jsonb_build_object(
        'id', v_id, 'token', p_token, 'name', v_name, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
EXCEPTION
    WHEN unique_violation THEN
        RAISE EXCEPTION 'COMMAND_CONFLICT';
END;
$$;

CREATE OR REPLACE FUNCTION operating_address_insert_ops(
    p_venue TEXT,
    p_token TEXT,
    p_tier wallet_tier,
    p_address TEXT,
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
    v_address TEXT;
    v_pattern TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    IF p_token IS NULL OR p_token = 'VND' OR NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_token) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_tier IS NULL OR p_tier NOT IN ('hot', 'warm', 'cold', 'treasury') THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_address := btrim(COALESCE(p_address, ''));
    IF v_address = '' OR length(v_address) > 128 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT address_pattern INTO v_pattern
    FROM asset_policies
    WHERE venue_id = p_venue AND token_ticker = p_token AND effective_at <= CURRENT_TIMESTAMP
    ORDER BY effective_at DESC
    LIMIT 1;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'CUSTODY_DISABLED';
    END IF;
    BEGIN
        IF v_address !~ v_pattern THEN
            RAISE EXCEPTION 'ADDRESS_INVALID';
        END IF;
    EXCEPTION
        WHEN invalid_regular_expression THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
    END;
    INSERT INTO custody_addresses (venue_id, token_ticker, tier, address)
    VALUES (p_venue, p_token, p_tier, v_address)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'operating_address_insert', jsonb_build_object(
        'id', v_id, 'token', p_token, 'tier', p_tier, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
EXCEPTION
    WHEN unique_violation THEN
        RAISE EXCEPTION 'COMMAND_CONFLICT';
END;
$$;

CREATE OR REPLACE FUNCTION custody_enable_ops(
    p_venue TEXT,
    p_token TEXT,
    p_actor UUID,
    p_reason TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor, p_venue, 'reconciliation', NULL);
    IF p_token IS NULL OR p_token = 'VND' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM enable_custody(p_venue, p_token, p_actor);
    PERFORM audit_staff(p_actor, 'custody_enable', jsonb_build_object(
        'token', p_token, 'reason', p_reason
    ));
END;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT EXECUTE ON FUNCTION
            chain_source_insert_ops(TEXT, TEXT, TEXT, UUID, UUID, TEXT),
            operating_address_insert_ops(TEXT, TEXT, wallet_tier, TEXT, UUID, UUID, TEXT),
            custody_enable_ops(TEXT, TEXT, UUID, TEXT),
            enable_custody(TEXT, TEXT, UUID)
            TO exchange_app;
        GRANT SELECT ON chain_sources, custody_addresses, halt_events TO exchange_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_ops') THEN
        GRANT EXECUTE ON FUNCTION
            chain_source_insert_ops(TEXT, TEXT, TEXT, UUID, UUID, TEXT),
            operating_address_insert_ops(TEXT, TEXT, wallet_tier, TEXT, UUID, UUID, TEXT),
            custody_enable_ops(TEXT, TEXT, UUID, TEXT)
            TO exchange_ops;
        GRANT SELECT ON chain_sources, custody_addresses, halt_events, asset_policies, asset_controls
            TO exchange_ops;
        REVOKE INSERT ON chain_sources, custody_addresses FROM exchange_ops;
        REVOKE ALL ON FUNCTION enable_custody(TEXT, TEXT, UUID) FROM exchange_ops;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping custody ops grants';
END $$;
