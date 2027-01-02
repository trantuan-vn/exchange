-- Staff portal inserts USDVND. The table stays insert-only.
-- Legal locks the rate; two legal seats write a new row.

CREATE OR REPLACE FUNCTION fx_rates_insert(
    p_venue TEXT,
    p_numerator NUMERIC,
    p_denominator NUMERIC,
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
    IF p_numerator IS NULL OR p_denominator IS NULL
        OR p_numerator <= 0 OR p_denominator <= 0
        OR p_numerator <> trunc(p_numerator)
        OR p_denominator <> trunc(p_denominator) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'legal', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO fx_rates (
        venue_id, pair, vnd_per_usd_numerator, vnd_per_usd_denominator, effective_at
    ) VALUES (
        p_venue, 'USDVND', p_numerator, p_denominator, v_at
    )
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'fx_rates', jsonb_build_object(
        'id', v_id, 'actor_b', p_actor_b, 'reason', p_reason, 'effective_at', v_at,
        'vnd_per_usd_numerator', p_numerator, 'vnd_per_usd_denominator', p_denominator
    ));
    RETURN v_id;
END;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_ops') THEN
        GRANT SELECT ON fx_rates TO exchange_ops;
        GRANT EXECUTE ON FUNCTION fx_rates_insert(TEXT, NUMERIC, NUMERIC, TIMESTAMPTZ, UUID, UUID, TEXT)
            TO exchange_ops;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT EXECUTE ON FUNCTION fx_rates_insert(TEXT, NUMERIC, NUMERIC, TIMESTAMPTZ, UUID, UUID, TEXT)
            TO exchange_app;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping fx rate ops grants';
END $$;
