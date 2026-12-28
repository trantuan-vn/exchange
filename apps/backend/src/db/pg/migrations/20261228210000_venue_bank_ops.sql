-- Staff declaration of the venue's own VND bank accounts, and opening the fiat door.
-- Insert only. The three purposes must exist with distinct HMACs before enable_fiat.

CREATE OR REPLACE FUNCTION venue_bank_insert_ops(
    p_venue TEXT,
    p_purpose bank_purpose,
    p_ciphertext BYTEA,
    p_hmac BYTEA,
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
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'legal', NULL);
    IF p_purpose IS NULL OR p_ciphertext IS NULL OR octet_length(p_ciphertext) = 0
       OR p_hmac IS NULL OR octet_length(p_hmac) = 0 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF EXISTS (
        SELECT 1 FROM venue_bank_accounts WHERE venue_id = p_venue AND purpose = p_purpose
    ) THEN
        RAISE EXCEPTION 'COMMAND_CONFLICT';
    END IF;
    INSERT INTO venue_bank_accounts (venue_id, purpose, account_ciphertext, account_hmac)
    VALUES (p_venue, p_purpose, p_ciphertext, p_hmac)
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'venue_bank_insert', jsonb_build_object(
        'purpose', p_purpose, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
EXCEPTION
    WHEN unique_violation THEN
        RAISE EXCEPTION 'COMMAND_CONFLICT';
END;
$$;

CREATE OR REPLACE FUNCTION venue_fiat_enable_ops(
    p_venue TEXT,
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
    PERFORM enable_fiat(p_venue, p_actor);
    PERFORM audit_staff(p_actor, 'venue_fiat_enable', jsonb_build_object('reason', p_reason));
END;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT EXECUTE ON FUNCTION
            venue_bank_insert_ops(TEXT, bank_purpose, BYTEA, BYTEA, UUID, UUID, TEXT),
            venue_fiat_enable_ops(TEXT, UUID, TEXT)
            TO exchange_app;
        GRANT SELECT ON venue_bank_accounts, asset_controls TO exchange_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_ops') THEN
        GRANT EXECUTE ON FUNCTION
            venue_bank_insert_ops(TEXT, bank_purpose, BYTEA, BYTEA, UUID, UUID, TEXT),
            venue_fiat_enable_ops(TEXT, UUID, TEXT)
            TO exchange_ops;
        GRANT SELECT ON venue_bank_accounts, asset_controls TO exchange_ops;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping venue bank ops grants';
END $$;
