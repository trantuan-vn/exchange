-- Staff portal inserts token price marks. The table stays insert-only.

CREATE OR REPLACE FUNCTION price_marks_insert(
    p_venue TEXT,
    p_token TEXT,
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
    IF p_token IS NULL OR length(trim(p_token)) = 0
        OR p_numerator IS NULL OR p_denominator IS NULL
        OR p_numerator <= 0 OR p_denominator <= 0
        OR p_numerator <> trunc(p_numerator)
        OR p_denominator <> trunc(p_denominator) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_token) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'legal', NULL);
    v_at := ops_effective_at(p_effective);
    INSERT INTO price_marks (
        venue_id, token_ticker, vnd_numerator, vnd_denominator, effective_at, created_by
    ) VALUES (
        p_venue, p_token, p_numerator, p_denominator, v_at, p_actor_a
    )
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'price_marks', jsonb_build_object(
        'id', v_id, 'actor_b', p_actor_b, 'reason', p_reason, 'effective_at', v_at,
        'token', p_token, 'vnd_numerator', p_numerator, 'vnd_denominator', p_denominator
    ));
    RETURN v_id;
END;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_ops') THEN
        GRANT SELECT ON price_marks TO exchange_ops;
        GRANT EXECUTE ON FUNCTION price_marks_insert(TEXT, TEXT, NUMERIC, NUMERIC, TIMESTAMPTZ, UUID, UUID, TEXT)
            TO exchange_ops;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT EXECUTE ON FUNCTION price_marks_insert(TEXT, TEXT, NUMERIC, NUMERIC, TIMESTAMPTZ, UUID, UUID, TEXT)
            TO exchange_app;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping price mark ops grants';
END $$;
