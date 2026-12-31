-- Staff-selected VND statement source. Insert only. fiatd reads the latest row.
-- Kinds: bank_api, file, napas. Credentials stay sealed.

CREATE TABLE fiat_feed_configs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL CHECK (kind IN ('bank_api', 'file', 'napas')),
    base_url TEXT,
    file_inbox TEXT,
    file_outbox TEXT,
    file_done TEXT,
    participant_id TEXT,
    credential_ciphertext BYTEA,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);
CREATE INDEX fiat_feed_configs_venue ON fiat_feed_configs (venue_id, created_at DESC);

CREATE TABLE fiat_feed_cursors (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    purpose TEXT NOT NULL,
    cursor TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (venue_id, purpose)
);

CREATE TABLE fiat_feed_files (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    file_name TEXT NOT NULL,
    imported_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (venue_id, file_name)
);

CREATE TABLE fiat_payouts (
    withdrawal_id UUID PRIMARY KEY REFERENCES withdrawal_requests (id),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    rail_ref TEXT NOT NULL,
    submitted_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE OR REPLACE FUNCTION fiat_feed_insert_ops(
    p_venue TEXT,
    p_kind TEXT,
    p_base_url TEXT,
    p_file_inbox TEXT,
    p_file_outbox TEXT,
    p_file_done TEXT,
    p_participant_id TEXT,
    p_credential BYTEA,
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
    v_kind TEXT := btrim(p_kind);
    v_url TEXT := NULLIF(btrim(COALESCE(p_base_url, '')), '');
    v_inbox TEXT := NULLIF(btrim(COALESCE(p_file_inbox, '')), '');
    v_outbox TEXT := NULLIF(btrim(COALESCE(p_file_outbox, '')), '');
    v_done TEXT := NULLIF(btrim(COALESCE(p_file_done, '')), '');
    v_participant TEXT := NULLIF(btrim(COALESCE(p_participant_id, '')), '');
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'reconciliation', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    IF v_kind NOT IN ('bank_api', 'file', 'napas') THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_kind IN ('bank_api', 'napas') THEN
        IF v_url IS NULL OR v_url !~ '^https?://[^[:space:]]+$' OR char_length(v_url) > 300 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF p_credential IS NULL OR octet_length(p_credential) = 0 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    END IF;
    IF v_kind = 'napas' AND (v_participant IS NULL OR char_length(v_participant) > 32) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_kind = 'file' THEN
        IF v_inbox IS NULL OR v_inbox !~ '^/' OR v_inbox LIKE '%..%' OR char_length(v_inbox) > 240 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF v_outbox IS NULL OR v_outbox !~ '^/' OR v_outbox LIKE '%..%' OR char_length(v_outbox) > 240 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF v_done IS NULL OR v_done !~ '^/' OR v_done LIKE '%..%' OR char_length(v_done) > 240 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    END IF;
    INSERT INTO fiat_feed_configs (
        venue_id, kind, base_url, file_inbox, file_outbox, file_done,
        participant_id, credential_ciphertext, actor_a, actor_b, reason
    ) VALUES (
        p_venue, v_kind, v_url, v_inbox, v_outbox, v_done,
        v_participant, p_credential, p_actor_a, p_actor_b, p_reason
    )
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'fiat_feed_insert', jsonb_build_object(
        'kind', v_kind, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
END;
$$;

REVOKE ALL ON FUNCTION fiat_feed_insert_ops(TEXT, TEXT, TEXT, TEXT, TEXT, TEXT, TEXT, BYTEA, UUID, UUID, TEXT) FROM PUBLIC;

DO $$
DECLARE
    v_role TEXT;
BEGIN
    FOREACH v_role IN ARRAY ARRAY['exchange_app', 'exchange_ops'] LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = v_role) THEN
            EXECUTE format(
                'GRANT EXECUTE ON FUNCTION fiat_feed_insert_ops(TEXT, TEXT, TEXT, TEXT, TEXT, TEXT, TEXT, BYTEA, UUID, UUID, TEXT) TO %I',
                v_role
            );
            EXECUTE format('GRANT SELECT ON fiat_feed_configs, fiat_feed_cursors, fiat_feed_files, fiat_payouts TO %I', v_role);
            EXECUTE format('REVOKE INSERT, UPDATE, DELETE ON fiat_feed_configs, fiat_feed_cursors, fiat_feed_files, fiat_payouts FROM %I', v_role);
        END IF;
    END LOOP;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_fiat') THEN
        GRANT SELECT ON fiat_feed_configs, payment_instructions, withdrawal_requests,
            asset_controls, pool_positions, house_deposit_refs, sweep_requests TO exchange_fiat;
        GRANT SELECT, INSERT, UPDATE ON fiat_feed_cursors TO exchange_fiat;
        GRANT SELECT, INSERT ON fiat_feed_files, fiat_payouts TO exchange_fiat;
        GRANT UPDATE (cursor, updated_at) ON fiat_feed_cursors TO exchange_fiat;
        GRANT UPDATE (status, tx_id) ON sweep_requests TO exchange_fiat;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping fiat feed grants';
END $$;
