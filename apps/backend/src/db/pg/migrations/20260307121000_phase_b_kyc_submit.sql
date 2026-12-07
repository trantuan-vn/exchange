-- Phase B: customer submission of a KYC application.
-- exchange_app cannot UPDATE accounts.status, parties or kyc_documents. The only customer edge,
-- draft -> in_review, goes through this function in one transaction.
-- Arguments carry sealed bytes and HMACs only; plaintext identity never reaches the database.

CREATE OR REPLACE FUNCTION submit_kyc_application(
    p_venue_id TEXT,
    p_account_id UUID,
    p_kind party_kind,
    p_id_hmac BYTEA,
    p_fields TEXT[],
    p_ciphertexts BYTEA[],
    p_document_ids UUID[],
    p_owner_hmacs BYTEA[],
    p_owner_names BYTEA[],
    p_owner_ids BYTEA[],
    p_ip TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_account accounts%ROWTYPE;
    v_party parties%ROWTYPE;
    v_app_id UUID;
    v_attached INT;
    v_kinds TEXT[];
    v_required TEXT[];
    v_owner_count INT := coalesce(cardinality(p_owner_hmacs), 0);
    v_documents JSONB;
BEGIN
    IF p_venue_id IS DISTINCT FROM 'vn' THEN
        RAISE EXCEPTION 'KYC_DISABLED';
    END IF;
    IF p_id_hmac IS NULL OR length(p_id_hmac) <> 32 THEN
        RAISE EXCEPTION 'KYC_INCOMPLETE';
    END IF;
    IF coalesce(cardinality(p_fields), 0) = 0
        OR cardinality(p_fields) IS DISTINCT FROM cardinality(p_ciphertexts) THEN
        RAISE EXCEPTION 'KYC_INCOMPLETE';
    END IF;
    IF coalesce(cardinality(p_document_ids), 0) = 0 THEN
        RAISE EXCEPTION 'KYC_INCOMPLETE';
    END IF;
    IF v_owner_count <> coalesce(cardinality(p_owner_names), 0)
        OR v_owner_count <> coalesce(cardinality(p_owner_ids), 0) THEN
        RAISE EXCEPTION 'KYC_INCOMPLETE';
    END IF;
    IF p_kind IN ('vn_organization', 'foreign_organization') THEN
        IF v_owner_count = 0 THEN
            RAISE EXCEPTION 'KYC_INCOMPLETE';
        END IF;
    ELSIF v_owner_count > 0 THEN
        RAISE EXCEPTION 'KYC_INCOMPLETE';
    END IF;

    SELECT * INTO v_account
    FROM accounts
    WHERE id = p_account_id AND venue_id = p_venue_id
    FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'FORBIDDEN';
    END IF;
    IF v_account.status = 'in_review' THEN
        RAISE EXCEPTION 'APPLICATION_PENDING';
    END IF;
    IF v_account.status <> 'draft' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    IF EXISTS (
        SELECT 1 FROM parties
        WHERE venue_id = p_venue_id AND id_hmac = p_id_hmac AND account_id <> p_account_id
    ) THEN
        RAISE EXCEPTION 'DUPLICATE_IDENTITY';
    END IF;

    SELECT * INTO v_party FROM parties WHERE account_id = p_account_id;
    IF NOT FOUND THEN
        BEGIN
            INSERT INTO parties (venue_id, account_id, kind, id_hmac)
            VALUES (p_venue_id, p_account_id, p_kind, p_id_hmac)
            RETURNING * INTO v_party;
        EXCEPTION
            WHEN unique_violation THEN
                RAISE EXCEPTION 'DUPLICATE_IDENTITY';
        END;
    ELSIF v_party.id_hmac <> p_id_hmac OR v_party.kind <> p_kind THEN
        -- Draft with an existing party means the previous application was rejected.
        IF v_party.id_hmac <> p_id_hmac THEN
            INSERT INTO party_id_history (party_id, id_hmac)
            VALUES (v_party.id, v_party.id_hmac);
        END IF;
        BEGIN
            UPDATE parties
            SET id_hmac = p_id_hmac, kind = p_kind
            WHERE id = v_party.id
            RETURNING * INTO v_party;
        EXCEPTION
            WHEN unique_violation THEN
                RAISE EXCEPTION 'DUPLICATE_IDENTITY';
        END;
    END IF;

    INSERT INTO kyc_applications (account_id, party_id)
    VALUES (p_account_id, v_party.id)
    RETURNING id INTO v_app_id;

    INSERT INTO party_attributes (party_id, application_id, field, ciphertext)
    SELECT v_party.id, v_app_id, t.field, t.ciphertext
    FROM unnest(p_fields, p_ciphertexts) AS t (field, ciphertext);

    UPDATE kyc_documents
    SET application_id = v_app_id
    WHERE id = ANY (p_document_ids)
      AND account_id = p_account_id
      AND application_id IS NULL;
    GET DIAGNOSTICS v_attached = ROW_COUNT;
    IF v_attached <> cardinality(p_document_ids) THEN
        RAISE EXCEPTION 'KYC_INCOMPLETE';
    END IF;

    -- Exactly the kinds apply_account_status requires, no duplicates and no extras.
    SELECT array_agg(kind ORDER BY kind) INTO v_kinds
    FROM kyc_documents
    WHERE application_id = v_app_id;
    v_required := CASE p_kind
        WHEN 'vn_individual' THEN ARRAY['face', 'id_back', 'id_front']
        WHEN 'foreign_individual' THEN ARRAY['passport']
        ELSE ARRAY['registration', 'resolution']
    END;
    IF v_kinds IS DISTINCT FROM v_required THEN
        RAISE EXCEPTION 'KYC_INCOMPLETE';
    END IF;

    IF v_owner_count > 0 THEN
        INSERT INTO beneficial_owners (party_id, application_id, owner_hmac, name_ciphertext, id_ciphertext)
        SELECT v_party.id, v_app_id, t.owner_hmac, t.name_ciphertext, t.id_ciphertext
        FROM unnest(p_owner_hmacs, p_owner_names, p_owner_ids)
            AS t (owner_hmac, name_ciphertext, id_ciphertext);
    END IF;

    UPDATE accounts SET status = 'in_review' WHERE id = p_account_id;
    INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
    VALUES (p_account_id, 'in_review', NULL, 'kyc_submitted');

    SELECT jsonb_agg(
        jsonb_build_object(
            'document_id', id,
            'kind', kind,
            'plaintext_sha256', encode(plaintext_sha256, 'hex'),
            'sealed_sha256', encode(sealed_sha256, 'hex')
        )
        ORDER BY kind, id
    ) INTO v_documents
    FROM kyc_documents
    WHERE application_id = v_app_id;

    INSERT INTO audit_log (actor_account_id, action, ip, detail)
    VALUES (
        p_account_id,
        'kyc_submitted',
        p_ip,
        jsonb_build_object(
            'application_id', v_app_id,
            'party_kind', p_kind::text,
            'documents', v_documents
        )
    );

    RETURN v_app_id;
END;
$$;

REVOKE ALL ON FUNCTION submit_kyc_application(
    TEXT, UUID, party_kind, BYTEA, TEXT[], BYTEA[], UUID[], BYTEA[], BYTEA[], BYTEA[], TEXT
) FROM PUBLIC;

DO $$
BEGIN
    BEGIN
        GRANT EXECUTE ON FUNCTION submit_kyc_application(
            TEXT, UUID, party_kind, BYTEA, TEXT[], BYTEA[], UUID[], BYTEA[], BYTEA[], BYTEA[], TEXT
        ) TO exchange_app;
    EXCEPTION
        WHEN undefined_object OR insufficient_privilege THEN
            RAISE NOTICE 'skipping exchange_app submit_kyc_application grant';
    END;
END $$;
