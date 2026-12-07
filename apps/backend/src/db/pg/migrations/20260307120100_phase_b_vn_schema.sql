-- no-transaction
-- Phase B: Vietnam venue, KYC, fees, tax, devices, market scope.
-- Not wrapped in one transaction: ALTER TYPE already committed in the prior
-- migration; role grants and CREATE ROLE cannot run inside a transaction.

INSERT INTO venues (id) VALUES ('vn') ON CONFLICT DO NOTHING;

CREATE TYPE account_status AS ENUM (
    'draft', 'in_review', 'approved', 'restricted', 'suspended', 'closed'
);
CREATE TYPE party_kind AS ENUM (
    'vn_individual', 'foreign_individual', 'vn_organization', 'foreign_organization'
);
CREATE TYPE investor_class AS ENUM ('domestic', 'foreign');
CREATE TYPE investor_scope AS ENUM ('any_verified', 'foreign_only');
CREATE TYPE market_status AS ENUM (
    'pending_notice', 'trading', 'post_only', 'halt', 'withdraw_only', 'delisted'
);
CREATE TYPE screening_outcome AS ENUM (
    'clear', 'hit_sanctions', 'hit_pep', 'inconclusive'
);

ALTER TABLE accounts
    ADD COLUMN status account_status NOT NULL DEFAULT 'draft',
    ADD COLUMN party_id UUID,
    ADD COLUMN investor_class investor_class;

UPDATE accounts SET status = 'approved' WHERE venue_id = 'internal';

CREATE TABLE parties (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    kind party_kind NOT NULL,
    id_hmac BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, id_hmac),
    UNIQUE (account_id)
);

ALTER TABLE accounts
    ADD CONSTRAINT accounts_party_fk FOREIGN KEY (party_id) REFERENCES parties (id);

CREATE TABLE party_id_history (
    id BIGSERIAL PRIMARY KEY,
    party_id UUID NOT NULL REFERENCES parties (id),
    id_hmac BYTEA NOT NULL,
    retired_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE party_attributes (
    id BIGSERIAL PRIMARY KEY,
    party_id UUID NOT NULL REFERENCES parties (id),
    application_id UUID NOT NULL,
    field TEXT NOT NULL,
    ciphertext BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE kyc_documents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    application_id UUID,
    kind TEXT NOT NULL,
    content_type TEXT NOT NULL,
    plaintext_sha256 BYTEA NOT NULL,
    sealed_sha256 BYTEA NOT NULL,
    byte_length INT NOT NULL CHECK (byte_length > 0 AND byte_length <= 8388608),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE kyc_applications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    party_id UUID NOT NULL REFERENCES parties (id),
    submitted_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    decision TEXT CHECK (decision IN ('approved', 'rejected')),
    decision_reason TEXT,
    decided_by UUID,
    decided_at TIMESTAMPTZ
);

ALTER TABLE party_attributes
    ADD CONSTRAINT party_attributes_application_fk
    FOREIGN KEY (application_id) REFERENCES kyc_applications (id);

CREATE TABLE beneficial_owners (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    party_id UUID NOT NULL REFERENCES parties (id),
    application_id UUID NOT NULL REFERENCES kyc_applications (id),
    owner_hmac BYTEA NOT NULL,
    name_ciphertext BYTEA NOT NULL,
    id_ciphertext BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE staff_members (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    display_name TEXT NOT NULL,
    subject_account_id UUID REFERENCES accounts (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE screening_results (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    application_id UUID NOT NULL REFERENCES kyc_applications (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    list_name TEXT NOT NULL,
    list_version TEXT NOT NULL,
    outcome screening_outcome NOT NULL,
    decided_by UUID NOT NULL REFERENCES staff_members (id),
    notes TEXT
);

CREATE TABLE account_status_events (
    id BIGSERIAL PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    status account_status NOT NULL,
    actor_staff_id UUID REFERENCES staff_members (id),
    reason TEXT,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE account_match_keys (
    account_id UUID NOT NULL REFERENCES accounts (id),
    owner_hmac BYTEA NOT NULL,
    PRIMARY KEY (account_id, owner_hmac)
);

CREATE TABLE devices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    user_agent TEXT NOT NULL DEFAULT '',
    ua_hash BYTEA NOT NULL,
    first_ip TEXT,
    last_ip TEXT,
    first_seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (account_id, ua_hash)
);

CREATE TABLE fee_schedules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT REFERENCES markets (id),
    maker_fee_bps INT NOT NULL CHECK (maker_fee_bps BETWEEN 0 AND 10000),
    taker_fee_bps INT NOT NULL CHECK (taker_fee_bps BETWEEN 0 AND 10000),
    vat_bps INT NOT NULL DEFAULT 0 CHECK (vat_bps BETWEEN 0 AND 10000),
    announced_at TIMESTAMPTZ NOT NULL,
    effective_at TIMESTAMPTZ NOT NULL,
    opening BOOLEAN NOT NULL DEFAULT FALSE,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (opening OR effective_at >= announced_at + INTERVAL '30 days'),
    CHECK (NOT opening OR market_id IS NULL)
);

CREATE UNIQUE INDEX fee_schedules_one_opening
    ON fee_schedules (venue_id) WHERE opening;

CREATE TABLE tax_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    withholding_bps INT NOT NULL CHECK (withholding_bps BETWEEN 0 AND 10000),
    rounding TEXT NOT NULL CHECK (rounding IN ('up', 'down')),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);

CREATE OR REPLACE FUNCTION tax_parameters_vn_only()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.withholding_bps > 0 AND NEW.venue_id <> 'vn' THEN
        RAISE EXCEPTION 'withholding_bps > 0 only allowed on venue vn';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER tax_parameters_vn_only
BEFORE INSERT ON tax_parameters
FOR EACH ROW
EXECUTE PROCEDURE tax_parameters_vn_only();

INSERT INTO tax_parameters (venue_id, withholding_bps, rounding, effective_at)
VALUES
    ('vn', 10, 'up', CURRENT_TIMESTAMP),
    ('internal', 0, 'up', CURRENT_TIMESTAMP);

CREATE TABLE tax_withholdings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    trade_id UUID NOT NULL UNIQUE REFERENCES trades (id),
    seller_account_id UUID NOT NULL REFERENCES accounts (id),
    quote_amount NUMERIC(39, 0) NOT NULL CHECK (quote_amount >= 0),
    tax_amount NUMERIC(39, 0) NOT NULL CHECK (tax_amount > 0),
    withholding_bps INT NOT NULL,
    rounding TEXT NOT NULL,
    parameter_id UUID NOT NULL REFERENCES tax_parameters (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE tax_lots (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    opened_by_trade_id UUID NOT NULL UNIQUE REFERENCES trades (id),
    original_size NUMERIC(39, 0) NOT NULL CHECK (original_size > 0),
    original_cost_quote NUMERIC(39, 0) NOT NULL CHECK (original_cost_quote >= 0),
    size_remaining NUMERIC(39, 0) NOT NULL CHECK (size_remaining >= 0),
    cost_remaining NUMERIC(39, 0) NOT NULL CHECK (cost_remaining >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE tax_lot_disposals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    trade_id UUID NOT NULL REFERENCES trades (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    open_lot_id UUID REFERENCES tax_lots (id),
    size NUMERIC(39, 0) NOT NULL CHECK (size > 0),
    cost_quote NUMERIC(39, 0),
    proceeds_quote NUMERIC(39, 0) NOT NULL CHECK (proceeds_quote >= 0),
    CHECK ((open_lot_id IS NULL) = (cost_quote IS NULL))
);

CREATE TABLE statement_lines (
    id BIGSERIAL PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    trade_id UUID NOT NULL REFERENCES trades (id),
    role TEXT NOT NULL CHECK (role IN ('buyer', 'seller')),
    quote_amount NUMERIC(39, 0) NOT NULL,
    fee_amount NUMERIC(39, 0) NOT NULL,
    vat_amount NUMERIC(39, 0) NOT NULL,
    tax_amount NUMERIC(39, 0) NOT NULL,
    fee_schedule_id UUID REFERENCES fee_schedules (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (trade_id, account_id, role)
);

CREATE TABLE listing_notices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT NOT NULL REFERENCES markets (id),
    reference TEXT NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

ALTER TABLE markets
    ADD COLUMN venue_id TEXT NOT NULL DEFAULT 'internal' REFERENCES venues (id),
    ADD COLUMN investor_scope investor_scope NOT NULL DEFAULT 'any_verified',
    ADD COLUMN status market_status NOT NULL DEFAULT 'trading',
    ADD COLUMN listing_notice_id UUID REFERENCES listing_notices (id);

ALTER TABLE markets ALTER COLUMN venue_id DROP DEFAULT;

CREATE OR REPLACE FUNCTION markets_vn_quote()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    vnd_decimals INT;
BEGIN
    IF NEW.venue_id = 'vn' THEN
        IF NEW.quote_ticker <> 'VND' THEN
            RAISE EXCEPTION 'QUOTE_NOT_VND';
        END IF;
        IF NEW.base_ticker = 'VND' THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        SELECT decimals INTO vnd_decimals FROM tokens WHERE ticker = 'VND';
        IF vnd_decimals IS NULL OR vnd_decimals <> 0 THEN
            RAISE EXCEPTION 'QUOTE_NOT_VND';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER markets_vn_quote
BEFORE INSERT OR UPDATE ON markets
FOR EACH ROW
EXECUTE PROCEDURE markets_vn_quote();

ALTER TABLE orders
    ADD COLUMN device_id UUID REFERENCES devices (id),
    ADD COLUMN client_ip TEXT,
    ADD COLUMN source TEXT,
    ADD COLUMN fee_schedule_id UUID REFERENCES fee_schedules (id);

ALTER TABLE trades
    ADD COLUMN fee_schedule_id UUID REFERENCES fee_schedules (id),
    ADD COLUMN buyer_vat NUMERIC(39, 0) NOT NULL DEFAULT 0,
    ADD COLUMN seller_vat NUMERIC(39, 0) NOT NULL DEFAULT 0,
    ADD COLUMN tax_amount NUMERIC(39, 0) NOT NULL DEFAULT 0,
    ADD COLUMN tax_parameter_id UUID REFERENCES tax_parameters (id);

ALTER TABLE engine_events
    ADD COLUMN device_id UUID REFERENCES devices (id);

ALTER TABLE ledger_entries
    ADD COLUMN trade_id UUID REFERENCES trades (id);

-- Allow ledger_account = tax with null owner (same shape as fee).
-- Phase A declared the owner check inline; PostgreSQL named it ledger_entries_check1.
ALTER TABLE ledger_entries DROP CONSTRAINT IF EXISTS ledger_entries_account_check;
ALTER TABLE ledger_entries DROP CONSTRAINT IF EXISTS ledger_entries_check1;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_account_check CHECK (
    (account IN ('client_available', 'client_locked') AND owner_account_id IS NOT NULL)
    OR (account IN ('fee', 'opening', 'tax') AND owner_account_id IS NULL)
);

CREATE OR REPLACE FUNCTION trades_no_related_party()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF EXISTS (
        SELECT 1
        FROM account_match_keys buyer
        JOIN account_match_keys seller
          ON seller.owner_hmac = buyer.owner_hmac
        WHERE buyer.account_id = NEW.buyer_account_id
          AND seller.account_id = NEW.seller_account_id
    ) THEN
        RAISE EXCEPTION 'RELATED_PARTY';
    END IF;
    RETURN NEW;
END;
$$;

CREATE CONSTRAINT TRIGGER trades_no_related_party
AFTER INSERT ON trades
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW
EXECUTE PROCEDURE trades_no_related_party();

CREATE OR REPLACE FUNCTION apply_account_status(
    p_account_id UUID,
    p_new_status account_status,
    p_actor_staff_id UUID,
    p_reason TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_account accounts%ROWTYPE;
    v_staff staff_members%ROWTYPE;
    v_app kyc_applications%ROWTYPE;
    v_party parties%ROWTYPE;
    v_screening screening_results%ROWTYPE;
    v_investor investor_class;
    v_kind party_kind;
    v_docs TEXT[];
    v_required TEXT[];
BEGIN
    IF p_reason IS NOT NULL AND length(p_reason) > 200 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_reason IS NOT NULL AND p_reason ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    SELECT * INTO v_account FROM accounts WHERE id = p_account_id FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    SELECT * INTO v_staff FROM staff_members WHERE id = p_actor_staff_id;
    IF NOT FOUND OR v_staff.venue_id <> v_account.venue_id THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_staff.subject_account_id IS NOT NULL AND v_staff.subject_account_id = p_account_id THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;

    IF p_new_status = 'approved' THEN
        IF v_account.status NOT IN ('in_review', 'restricted', 'suspended') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;

        -- Restore from restricted/suspended keeps existing party and match keys.
        IF v_account.status IN ('restricted', 'suspended') THEN
            UPDATE accounts SET status = 'approved' WHERE id = p_account_id;
            INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
            VALUES (p_account_id, 'approved', p_actor_staff_id, p_reason);
            INSERT INTO audit_log (actor_account_id, action, detail)
            VALUES (
                NULL,
                'account_approved',
                jsonb_build_object('account_id', p_account_id, 'staff_id', p_actor_staff_id, 'restored', true)
            );
            RETURN;
        END IF;

        SELECT * INTO v_app
        FROM kyc_applications
        WHERE account_id = p_account_id
        ORDER BY submitted_at DESC
        LIMIT 1;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'KYC_INCOMPLETE';
        END IF;

        SELECT * INTO v_party FROM parties WHERE id = v_app.party_id;
        v_kind := v_party.kind;

        SELECT * INTO v_screening
        FROM screening_results
        WHERE application_id = v_app.id
        ORDER BY at DESC
        LIMIT 1;
        IF NOT FOUND OR v_screening.outcome <> 'clear' THEN
            RAISE EXCEPTION 'SCREENING_REQUIRED';
        END IF;

        IF v_kind IN ('vn_organization', 'foreign_organization') THEN
            IF NOT EXISTS (SELECT 1 FROM beneficial_owners WHERE application_id = v_app.id) THEN
                RAISE EXCEPTION 'KYC_INCOMPLETE';
            END IF;
        END IF;

        SELECT array_agg(kind ORDER BY kind) INTO v_docs
        FROM kyc_documents
        WHERE application_id = v_app.id;

        v_required := CASE v_kind
            WHEN 'vn_individual' THEN ARRAY['face', 'id_back', 'id_front']
            WHEN 'foreign_individual' THEN ARRAY['passport']
            ELSE ARRAY['registration', 'resolution']
        END;
        IF v_docs IS NULL OR v_docs <> v_required THEN
            RAISE EXCEPTION 'KYC_INCOMPLETE';
        END IF;

        v_investor := CASE
            WHEN v_kind IN ('vn_individual', 'vn_organization') THEN 'domestic'::investor_class
            ELSE 'foreign'::investor_class
        END;

        DELETE FROM account_match_keys WHERE account_id = p_account_id;
        IF v_kind IN ('vn_individual', 'foreign_individual') THEN
            INSERT INTO account_match_keys (account_id, owner_hmac)
            VALUES (p_account_id, v_party.id_hmac);
        ELSE
            INSERT INTO account_match_keys (account_id, owner_hmac)
            SELECT DISTINCT p_account_id, owner_hmac
            FROM beneficial_owners
            WHERE application_id = v_app.id;
        END IF;
        IF NOT EXISTS (SELECT 1 FROM account_match_keys WHERE account_id = p_account_id) THEN
            RAISE EXCEPTION 'KYC_INCOMPLETE';
        END IF;

        UPDATE accounts
        SET status = 'approved',
            party_id = v_party.id,
            investor_class = v_investor
        WHERE id = p_account_id;

        UPDATE kyc_applications
        SET decision = 'approved',
            decided_by = p_actor_staff_id,
            decided_at = CURRENT_TIMESTAMP,
            decision_reason = p_reason
        WHERE id = v_app.id;

        INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
        VALUES (p_account_id, 'approved', p_actor_staff_id, p_reason);

        INSERT INTO audit_log (actor_account_id, action, detail)
        VALUES (
            NULL,
            'account_approved',
            jsonb_build_object(
                'account_id', p_account_id,
                'staff_id', p_actor_staff_id,
                'party_kind', v_kind::text
            )
        );
        RETURN;
    END IF;

    IF p_new_status = 'draft' THEN
        IF v_account.status <> 'in_review' THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        UPDATE kyc_applications
        SET decision = 'rejected',
            decided_by = p_actor_staff_id,
            decided_at = CURRENT_TIMESTAMP,
            decision_reason = p_reason
        WHERE id = (
            SELECT id FROM kyc_applications
            WHERE account_id = p_account_id AND decision IS NULL
            ORDER BY submitted_at DESC
            LIMIT 1
        );
        UPDATE accounts SET status = 'draft' WHERE id = p_account_id;
        INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
        VALUES (p_account_id, 'draft', p_actor_staff_id, p_reason);
        RETURN;
    END IF;

    IF p_new_status IN ('restricted', 'suspended') THEN
        IF v_account.status NOT IN ('approved', 'restricted', 'suspended') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        UPDATE accounts SET status = p_new_status WHERE id = p_account_id;
        INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
        VALUES (p_account_id, p_new_status, p_actor_staff_id, p_reason);
        RETURN;
    END IF;

    IF p_new_status = 'closed' THEN
        IF v_account.status NOT IN ('approved', 'restricted', 'suspended') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        UPDATE accounts SET status = 'closed' WHERE id = p_account_id;
        INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
        VALUES (p_account_id, 'closed', p_actor_staff_id, p_reason);
        RETURN;
    END IF;

    RAISE EXCEPTION 'INVALID_PARAMETER';
END;
$$;

DO $$
BEGIN
    BEGIN
        GRANT SELECT, INSERT ON parties, party_attributes, party_id_history,
            kyc_documents, kyc_applications, beneficial_owners, screening_results,
            staff_members, account_status_events, fee_schedules, tax_parameters,
            tax_withholdings, tax_lots, tax_lot_disposals, statement_lines,
            listing_notices TO exchange_app;
        GRANT SELECT, INSERT, UPDATE, DELETE ON account_match_keys, devices TO exchange_app;
        GRANT SELECT ON fee_schedules, tax_parameters TO exchange_app;
        GRANT EXECUTE ON FUNCTION apply_account_status(UUID, account_status, UUID, TEXT) TO exchange_app;
        -- Application role must not UPDATE accounts.status directly.
        REVOKE UPDATE ON accounts FROM exchange_app;
        GRANT UPDATE (party_id, investor_class, signing_address) ON accounts TO exchange_app;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO exchange_app;
    EXCEPTION
        WHEN undefined_object OR insufficient_privilege THEN
            RAISE NOTICE 'skipping exchange_app phase B grants';
    END;
END $$;
