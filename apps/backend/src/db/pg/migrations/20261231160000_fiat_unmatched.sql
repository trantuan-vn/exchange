-- Two reconciliation officers may rematch or return an unmatched VND deposit.
-- Automatic matching is unchanged. The counterparty number is sealed so a return can pay it back.

ALTER TABLE bank_statement_lines
    ADD COLUMN counterparty_account_ciphertext BYTEA,
    ADD COLUMN counterparty_name_ciphertext BYTEA;

ALTER TABLE bank_statement_lines
    DROP CONSTRAINT bank_statement_lines_status_check;

ALTER TABLE bank_statement_lines
    ADD CONSTRAINT bank_statement_lines_status_check
    CHECK (status IN (
        'imported', 'unmatched', 'credited', 'settled', 'rejected', 'returning', 'returned'
    ));

CREATE TABLE fiat_unmatched_actions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    statement_line_id UUID NOT NULL REFERENCES bank_statement_lines (id),
    kind TEXT NOT NULL CHECK (kind IN ('rematch', 'refund')),
    account_id UUID REFERENCES accounts (id),
    reference_code TEXT,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    reason TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('posted', 'awaiting_bank', 'returned', 'rejected')),
    rail_ref TEXT,
    submitted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (
        (kind = 'rematch' AND account_id IS NOT NULL AND reference_code IS NULL AND status = 'posted')
        OR (kind = 'refund' AND account_id IS NULL AND reference_code IS NOT NULL)
    )
);

CREATE UNIQUE INDEX fiat_unmatched_refund_ref
    ON fiat_unmatched_actions (venue_id, reference_code)
    WHERE reference_code IS NOT NULL;

CREATE UNIQUE INDEX fiat_unmatched_one_open_refund
    ON fiat_unmatched_actions (statement_line_id)
    WHERE kind = 'refund' AND status = 'awaiting_bank';

CREATE INDEX fiat_unmatched_actions_line
    ON fiat_unmatched_actions (statement_line_id, created_at DESC);

CREATE OR REPLACE FUNCTION fiat_unmatched_rematch(
    p_venue TEXT,
    p_line UUID,
    p_account UUID,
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
    v_status TEXT;
    v_amount NUMERIC;
    v_purpose TEXT;
    v_account_status TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'reconciliation', p_account);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', p_account);
    SELECT l.status, l.amount, v.purpose::TEXT
      INTO v_status, v_amount, v_purpose
      FROM bank_statement_lines l
      JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
     WHERE l.id = p_line AND v.venue_id = p_venue
     FOR UPDATE OF l;
    IF NOT FOUND OR v_purpose <> 'client' OR v_amount <= 0 OR v_status <> 'unmatched' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT status::TEXT INTO v_account_status
      FROM accounts WHERE id = p_account AND venue_id = p_venue;
    IF v_account_status IS DISTINCT FROM 'approved' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO fiat_unmatched_actions (
        venue_id, statement_line_id, kind, account_id, actor_a, actor_b, reason, status
    ) VALUES (
        p_venue, p_line, 'rematch', p_account, p_actor_a, p_actor_b, btrim(p_reason), 'posted'
    )
    RETURNING id INTO v_id;
    UPDATE bank_statement_lines SET status = 'credited' WHERE id = p_line;
    PERFORM audit_staff(p_actor_a, 'fiat_unmatched_rematch', jsonb_build_object(
        'statement_line_id', p_line, 'account_id', p_account, 'actor_b', p_actor_b, 'reason', btrim(p_reason)
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION fiat_unmatched_refund(
    p_venue TEXT,
    p_line UUID,
    p_reference TEXT,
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
    v_status TEXT;
    v_amount NUMERIC;
    v_purpose TEXT;
    v_ref TEXT := upper(btrim(COALESCE(p_reference, '')));
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'reconciliation', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    IF v_ref !~ '^RF[0-9A-HJKMNP-TV-Z]{10}$' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT l.status, l.amount, v.purpose::TEXT
      INTO v_status, v_amount, v_purpose
      FROM bank_statement_lines l
      JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
     WHERE l.id = p_line AND v.venue_id = p_venue
     FOR UPDATE OF l;
    IF NOT FOUND OR v_purpose <> 'client' OR v_amount <= 0 OR v_status <> 'unmatched' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO fiat_unmatched_actions (
        venue_id, statement_line_id, kind, reference_code, actor_a, actor_b, reason, status
    ) VALUES (
        p_venue, p_line, 'refund', v_ref, p_actor_a, p_actor_b, btrim(p_reason), 'awaiting_bank'
    )
    RETURNING id INTO v_id;
    UPDATE bank_statement_lines SET status = 'returning' WHERE id = p_line;
    PERFORM audit_staff(p_actor_a, 'fiat_unmatched_refund', jsonb_build_object(
        'statement_line_id', p_line, 'reference', v_ref, 'actor_b', p_actor_b, 'reason', btrim(p_reason)
    ));
    RETURN v_id;
END;
$$;

REVOKE ALL ON FUNCTION fiat_unmatched_rematch(TEXT, UUID, UUID, UUID, UUID, TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION fiat_unmatched_refund(TEXT, UUID, TEXT, UUID, UUID, TEXT) FROM PUBLIC;

DO $$
DECLARE
    v_role TEXT;
BEGIN
    FOREACH v_role IN ARRAY ARRAY['exchange_app', 'exchange_ops'] LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = v_role) THEN
            EXECUTE format(
                'GRANT EXECUTE ON FUNCTION fiat_unmatched_rematch(TEXT, UUID, UUID, UUID, UUID, TEXT) TO %I',
                v_role
            );
            EXECUTE format(
                'GRANT EXECUTE ON FUNCTION fiat_unmatched_refund(TEXT, UUID, TEXT, UUID, UUID, TEXT) TO %I',
                v_role
            );
            EXECUTE format('GRANT SELECT ON fiat_unmatched_actions TO %I', v_role);
            EXECUTE format(
                'REVOKE INSERT, UPDATE, DELETE ON fiat_unmatched_actions FROM %I',
                v_role
            );
        END IF;
    END LOOP;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_ops') THEN
        GRANT SELECT ON bank_statement_lines, venue_bank_accounts, client_bank_accounts, accounts
            TO exchange_ops;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_fiat') THEN
        GRANT SELECT ON fiat_unmatched_actions, client_bank_accounts TO exchange_fiat;
        GRANT UPDATE (status) ON bank_statement_lines TO exchange_fiat;
        GRANT UPDATE (status, rail_ref, submitted_at) ON fiat_unmatched_actions TO exchange_fiat;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping unmatched fiat grants';
END $$;
