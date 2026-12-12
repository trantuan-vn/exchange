-- no-transaction
-- Phase E: pilot gates, house book, daily close, filings, drills (spec 05).

DO $$
DECLARE
    constraint_name TEXT;
BEGIN
    FOR constraint_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'venue_controls'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) ILIKE '%house_enabled%'
          AND pg_get_constraintdef(oid) NOT ILIKE '%issuance_enabled%'
    LOOP
        EXECUTE format('ALTER TABLE venue_controls DROP CONSTRAINT %I', constraint_name);
    END LOOP;
END $$;

CREATE TYPE account_kind AS ENUM ('customer', 'house');
CREATE TYPE custody_book AS ENUM ('client', 'house');
CREATE TYPE asset_network AS ENUM ('sim', 'bitcoin', 'evm', 'other');

ALTER TABLE accounts
    ADD COLUMN kind account_kind NOT NULL DEFAULT 'customer';

CREATE UNIQUE INDEX accounts_one_house
    ON accounts (venue_id) WHERE kind = 'house';

CREATE OR REPLACE FUNCTION accounts_kind_immutable()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.kind IS DISTINCT FROM OLD.kind THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER accounts_kind_immutable
BEFORE UPDATE OF kind ON accounts
FOR EACH ROW
EXECUTE PROCEDURE accounts_kind_immutable();

ALTER TABLE custody_addresses
    ADD COLUMN book custody_book NOT NULL DEFAULT 'client';

ALTER TABLE asset_policies
    ADD COLUMN network asset_network NOT NULL DEFAULT 'sim';

ALTER TABLE venue_controls
    ADD COLUMN pilot_open BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN pilot_opened_at TIMESTAMPTZ,
    ADD COLUMN house_trading_halted BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE reconciliations
    ADD COLUMN book custody_book NOT NULL DEFAULT 'client';

ALTER TABLE incidents
    ADD COLUMN drill BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE disclosures
    ADD COLUMN drill BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE sweep_requests
    ADD COLUMN pool TEXT NOT NULL DEFAULT 'client'
        CHECK (pool IN ('client', 'house'));

ALTER TABLE surveillance_parameters
    ADD COLUMN house_share_bps INT NOT NULL DEFAULT 10000
        CHECK (house_share_bps BETWEEN 1 AND 10000),
    ADD COLUMN house_window_seconds INT NOT NULL DEFAULT 3600
        CHECK (house_window_seconds > 0);

ALTER TABLE surveillance_alerts DROP CONSTRAINT IF EXISTS surveillance_alerts_rule_check;
ALTER TABLE surveillance_alerts ADD CONSTRAINT surveillance_alerts_rule_check CHECK (rule IN (
    'wash', 'cancel_burst', 'price_push',
    'risky_withdraw', 'shared_device', 'pass_through', 'house_dominance'
));

ALTER TABLE kyc_applications
    ADD COLUMN channel TEXT NOT NULL DEFAULT 'customer';

CREATE TABLE operating_authorizations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    license_ref TEXT NOT NULL,
    license_granted_on DATE NOT NULL,
    assessment_ref TEXT NOT NULL,
    pentest_ref TEXT NOT NULL,
    log_sink_ref TEXT NOT NULL,
    network_ref TEXT NOT NULL,
    cold_key_ref TEXT NOT NULL,
    bank_attestation_ref TEXT NOT NULL,
    test_fixture BOOLEAN NOT NULL DEFAULT FALSE,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (char_length(license_ref) BETWEEN 4 AND 128),
    CHECK (char_length(assessment_ref) BETWEEN 4 AND 128),
    CHECK (char_length(pentest_ref) BETWEEN 4 AND 128),
    CHECK (char_length(log_sink_ref) BETWEEN 4 AND 128),
    CHECK (char_length(network_ref) BETWEEN 4 AND 128),
    CHECK (char_length(cold_key_ref) BETWEEN 4 AND 128),
    CHECK (char_length(bank_attestation_ref) BETWEEN 4 AND 128)
);

CREATE TABLE drill_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL CHECK (kind IN ('restore', 'hot_wallet', 'disclosure')),
    outcome TEXT NOT NULL CHECK (outcome IN ('passed', 'failed')),
    rpo_seconds INT,
    read_door_seconds INT,
    retired_address TEXT,
    replacement_address TEXT,
    test_fixture BOOLEAN NOT NULL DEFAULT FALSE,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (kind <> 'restore' OR (rpo_seconds IS NOT NULL AND read_door_seconds IS NOT NULL)),
    CHECK (kind <> 'hot_wallet' OR (retired_address IS NOT NULL AND replacement_address IS NOT NULL AND retired_address <> replacement_address))
);

CREATE TABLE market_risk (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    market_id TEXT NOT NULL REFERENCES markets (id),
    max_slippage_bps INT NOT NULL CHECK (max_slippage_bps BETWEEN 1 AND 10000),
    effective_at TIMESTAMPTZ NOT NULL,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    UNIQUE (market_id, effective_at)
);

CREATE TABLE go_live_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT NOT NULL REFERENCES markets (id),
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE house_limits (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    orders_per_second INT NOT NULL CHECK (orders_per_second > 0),
    max_atoms NUMERIC(39, 0) NOT NULL CHECK (max_atoms > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    CHECK (actor_a <> actor_b)
);

CREATE TABLE house_beneficiaries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    address TEXT NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, address),
    CHECK (actor_a <> actor_b)
);

CREATE TABLE pool_positions (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    owed_to_house NUMERIC(39, 0) NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (venue_id, token_ticker)
);

CREATE TABLE pool_transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    direction TEXT NOT NULL CHECK (direction IN ('to_house', 'to_client')),
    status TEXT NOT NULL CHECK (status IN ('awaiting_bank', 'in_flight', 'posted')),
    reference TEXT NOT NULL UNIQUE,
    tx_id UUID,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE daily_closes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    book_date DATE NOT NULL,
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    book custody_book NOT NULL,
    clean BOOLEAN NOT NULL,
    reason TEXT,
    content_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE regulatory_filings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    month TEXT NOT NULL,
    report_id UUID NOT NULL REFERENCES regulatory_reports (id),
    content_sha256 BYTEA NOT NULL,
    mof_ref TEXT NOT NULL,
    mps_ref TEXT NOT NULL,
    sbv_ref TEXT NOT NULL,
    as_of TIMESTAMPTZ NOT NULL,
    on_time BOOLEAN NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (char_length(mof_ref) >= 4),
    CHECK (char_length(mps_ref) >= 4),
    CHECK (char_length(sbv_ref) >= 4)
);

CREATE TABLE house_deposit_refs (
    venue_id TEXT PRIMARY KEY REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    reference TEXT NOT NULL UNIQUE,
    bank_hmac BYTEA,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

ALTER TABLE ledger_entries DROP CONSTRAINT IF EXISTS ledger_entries_account_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_account_check CHECK (
    (account IN ('client_available', 'client_locked', 'withdrawal_broadcast', 'shortfall', 'house', 'house_locked')
        AND owner_account_id IS NOT NULL)
    OR account = 'suspense'
    OR (account IN (
        'client_custody', 'operating_float', 'network_fee', 'bank_client', 'bank_fee_tax',
        'bank_house', 'house_custody',
        'fee', 'tax', 'opening'
    ) AND owner_account_id IS NULL)
);
ALTER TABLE ledger_entries DROP CONSTRAINT IF EXISTS ledger_entries_token_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_token_check CHECK (
    (account NOT IN ('client_custody', 'house_custody', 'withdrawal_broadcast', 'network_fee') OR token_ticker <> 'VND')
    AND (account NOT IN ('bank_client', 'bank_fee_tax', 'bank_house') OR token_ticker = 'VND')
);

CREATE OR REPLACE FUNCTION disclosures_drill_guard()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_drill BOOLEAN;
BEGIN
    IF NEW.kind = 'incident' AND NEW.incident_id IS NOT NULL THEN
        SELECT drill INTO v_drill FROM incidents WHERE id = NEW.incident_id;
        IF v_drill IS NULL OR NEW.drill IS DISTINCT FROM v_drill THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF NEW.drill AND (NEW.title IS NULL OR NEW.title NOT LIKE 'Diễn tập:%') THEN
            RAISE EXCEPTION 'DRILL_LABEL';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER disclosures_drill_guard
BEFORE INSERT OR UPDATE ON disclosures
FOR EACH ROW
EXECUTE PROCEDURE disclosures_drill_guard();

CREATE OR REPLACE FUNCTION pool_tx_guard()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_tx UUID;
    v_house INT;
    v_client INT;
    v_trade UUID;
    v_buyer UUID;
    v_seller UUID;
    v_owner UUID;
BEGIN
    FOR v_tx IN SELECT DISTINCT tx_id FROM ledger_entries WHERE tx_id = NEW.tx_id
    LOOP
        SELECT COUNT(*) INTO v_house
        FROM ledger_entries
        WHERE tx_id = v_tx AND account IN ('house', 'house_locked');
        SELECT COUNT(*) INTO v_client
        FROM ledger_entries
        WHERE tx_id = v_tx AND account IN ('client_available', 'client_locked');
        IF v_house > 0 AND v_client > 0 THEN
            SELECT trade_id INTO v_trade
            FROM ledger_entries
            WHERE tx_id = v_tx AND trade_id IS NOT NULL
            LIMIT 1;
            IF v_trade IS NULL THEN
                RAISE EXCEPTION 'POOL_MISMATCH';
            END IF;
            SELECT buyer_account_id, seller_account_id INTO v_buyer, v_seller
            FROM trades WHERE id = v_trade;
            IF NOT EXISTS (
                SELECT 1 FROM accounts
                WHERE id IN (v_buyer, v_seller) AND kind = 'house'
            ) THEN
                RAISE EXCEPTION 'POOL_MISMATCH';
            END IF;
            FOR v_owner IN
                SELECT DISTINCT owner_account_id
                FROM ledger_entries
                WHERE tx_id = v_tx
                  AND account IN ('client_available', 'client_locked')
                  AND owner_account_id IS NOT NULL
            LOOP
                IF v_owner <> v_buyer AND v_owner <> v_seller THEN
                    RAISE EXCEPTION 'POOL_MISMATCH';
                END IF;
            END LOOP;
        END IF;
    END LOOP;
    RETURN NEW;
END;
$$;

CREATE CONSTRAINT TRIGGER pool_tx_guard
AFTER INSERT ON ledger_entries
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW
EXECUTE PROCEDURE pool_tx_guard();

CREATE OR REPLACE FUNCTION authorization_record(
    p_venue TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_license TEXT,
    p_granted DATE,
    p_assessment TEXT,
    p_pentest TEXT,
    p_logs TEXT,
    p_network TEXT,
    p_cold TEXT,
    p_bank TEXT,
    p_fixture BOOLEAN
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_ref TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    IF staff_has_role(p_actor_a, 'legal') AND staff_has_role(p_actor_b, 'engineering') THEN
        PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
        PERFORM assert_staff(p_actor_b, p_venue, 'engineering', NULL);
    ELSIF staff_has_role(p_actor_a, 'engineering') AND staff_has_role(p_actor_b, 'legal') THEN
        PERFORM assert_staff(p_actor_a, p_venue, 'engineering', NULL);
        PERFORM assert_staff(p_actor_b, p_venue, 'legal', NULL);
    ELSE
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    FOREACH v_ref IN ARRAY ARRAY[p_license, p_assessment, p_pentest, p_logs, p_network, p_cold, p_bank]
    LOOP
        IF v_ref IS NULL OR char_length(v_ref) < 4 OR char_length(v_ref) > 128 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF lower(v_ref) IN ('null', 'test', 'fixture', 'todo') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF NOT COALESCE(p_fixture, FALSE) AND v_ref LIKE 'fixture:%' THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF COALESCE(p_fixture, FALSE) AND v_ref NOT LIKE 'fixture:%' AND lower(v_ref) IN ('null', 'test', 'fixture', 'todo') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    END LOOP;
    IF p_granted IS NULL OR p_granted > CURRENT_DATE THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO operating_authorizations (
        venue_id, license_ref, license_granted_on, assessment_ref, pentest_ref,
        log_sink_ref, network_ref, cold_key_ref, bank_attestation_ref, test_fixture, actor_a, actor_b
    ) VALUES (
        p_venue, p_license, p_granted, p_assessment, p_pentest,
        p_logs, p_network, p_cold, p_bank, COALESCE(p_fixture, FALSE), p_actor_a, p_actor_b
    ) RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION drill_record(
    p_venue TEXT,
    p_kind TEXT,
    p_outcome TEXT,
    p_rpo INT,
    p_read INT,
    p_retired TEXT,
    p_replacement TEXT,
    p_fixture BOOLEAN,
    p_actor_a UUID,
    p_actor_b UUID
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
    PERFORM assert_staff(p_actor_a, p_venue, 'engineering', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    INSERT INTO drill_runs (
        venue_id, kind, outcome, rpo_seconds, read_door_seconds,
        retired_address, replacement_address, test_fixture, actor_a, actor_b
    ) VALUES (
        p_venue, p_kind, p_outcome, p_rpo, p_read, p_retired, p_replacement,
        COALESCE(p_fixture, FALSE), p_actor_a, p_actor_b
    ) RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION pilot_missing(p_venue TEXT, p_accept_fixture BOOLEAN)
RETURNS TEXT[]
LANGUAGE plpgsql
STABLE
AS $$
DECLARE
    v_auth operating_authorizations%ROWTYPE;
    v_missing TEXT[] := ARRAY[]::TEXT[];
    v_banks INT;
    v_file_ok BOOLEAN := TRUE;
BEGIN
    SELECT * INTO v_auth
    FROM operating_authorizations
    WHERE venue_id = p_venue
      AND (p_accept_fixture OR NOT test_fixture)
    ORDER BY created_at DESC, id DESC
    LIMIT 1;
    IF NOT FOUND THEN
        RETURN ARRAY['license','assessment','pentest','logs','network','cold_key','bank_letter','banks','restore_drill','hot_wallet_drill','procedure'];
    END IF;
    IF char_length(v_auth.license_ref) < 4 OR v_auth.license_granted_on > CURRENT_DATE THEN
        v_missing := array_append(v_missing, 'license');
    END IF;
    IF char_length(v_auth.assessment_ref) < 4 THEN v_missing := array_append(v_missing, 'assessment'); END IF;
    IF char_length(v_auth.pentest_ref) < 4 THEN v_missing := array_append(v_missing, 'pentest'); END IF;
    IF char_length(v_auth.log_sink_ref) < 4 THEN v_missing := array_append(v_missing, 'logs'); END IF;
    IF char_length(v_auth.network_ref) < 4 THEN v_missing := array_append(v_missing, 'network'); END IF;
    IF char_length(v_auth.cold_key_ref) < 4 THEN v_missing := array_append(v_missing, 'cold_key'); END IF;
    IF char_length(v_auth.bank_attestation_ref) < 4 THEN v_missing := array_append(v_missing, 'bank_letter'); END IF;

    SELECT COUNT(DISTINCT purpose) INTO v_banks
    FROM venue_bank_accounts WHERE venue_id = p_venue AND purpose IN ('client', 'fee_tax', 'house');
    IF v_banks < 3 OR (SELECT COUNT(DISTINCT account_hmac) FROM venue_bank_accounts WHERE venue_id = p_venue AND purpose IN ('client','fee_tax','house')) < 3 THEN
        v_missing := array_append(v_missing, 'banks');
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM drill_runs
        WHERE venue_id = p_venue AND kind = 'restore' AND outcome = 'passed'
          AND rpo_seconds <= 300 AND read_door_seconds <= 14400
          AND (p_accept_fixture OR NOT test_fixture)
    ) THEN
        v_missing := array_append(v_missing, 'restore_drill');
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM drill_runs d
        WHERE d.venue_id = p_venue AND d.kind = 'hot_wallet' AND d.outcome = 'passed'
          AND d.retired_address IS DISTINCT FROM d.replacement_address
          AND (p_accept_fixture OR NOT d.test_fixture)
          AND EXISTS (
              SELECT 1 FROM custody_addresses c
              WHERE c.venue_id = p_venue AND c.address = d.replacement_address
          )
    ) THEN
        v_missing := array_append(v_missing, 'hot_wallet_drill');
    END IF;
    RETURN v_missing;
END;
$$;

CREATE OR REPLACE FUNCTION pilot_arm(
    p_venue TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_accept_fixture BOOLEAN,
    p_procedure_ok BOOLEAN
) RETURNS JSONB
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_missing TEXT[];
    v_open BOOLEAN;
    v_market TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    SELECT pilot_open INTO v_open FROM venue_controls WHERE venue_id = p_venue FOR UPDATE;
    IF v_open THEN
        RETURN jsonb_build_object('pilot_open', TRUE);
    END IF;
    v_missing := pilot_missing(p_venue, COALESCE(p_accept_fixture, FALSE));
    IF NOT COALESCE(p_procedure_ok, FALSE) THEN
        v_missing := array_append(v_missing, 'procedure');
    END IF;
    IF COALESCE(array_length(v_missing, 1), 0) > 0 THEN
        RAISE EXCEPTION 'PILOT_BLOCKED'
            USING DETAIL = array_to_string(v_missing, ',');
    END IF;
    UPDATE venue_controls
    SET pilot_open = TRUE, pilot_opened_at = CURRENT_TIMESTAMP
    WHERE venue_id = p_venue;
    FOR v_market IN
        SELECT id FROM markets
        WHERE venue_id = p_venue AND status IN ('trading', 'post_only')
    LOOP
        UPDATE markets SET status = 'halt' WHERE id = v_market;
        INSERT INTO market_status_events (market_id, status, reason, actor_a, actor_b)
        VALUES (v_market, 'halt', 'pilot_arm', p_actor_a, p_actor_b);
    END LOOP;
    UPDATE asset_controls SET credits_enabled = FALSE WHERE venue_id = p_venue;
    PERFORM audit_staff(p_actor_a, 'pilot_armed', jsonb_build_object('ready', jsonb_build_array(
        'license','assessment','pentest','logs','network','cold_key','bank_letter','banks','restore_drill','hot_wallet_drill','procedure'
    )));
    RETURN jsonb_build_object('pilot_open', TRUE);
END;
$$;

CREATE OR REPLACE FUNCTION house_enable_flag(p_venue TEXT)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    UPDATE venue_controls SET house_enabled = TRUE WHERE venue_id = p_venue;
END;
$$;

CREATE OR REPLACE FUNCTION market_risk_insert(
    p_market TEXT,
    p_bps INT,
    p_effective TIMESTAMPTZ,
    p_actor UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
    v_id UUID;
BEGIN
    SELECT venue_id INTO v_venue FROM markets WHERE id = p_market;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor, v_venue, 'market', NULL);
    INSERT INTO market_risk (market_id, max_slippage_bps, effective_at, created_by)
    VALUES (p_market, p_bps, COALESCE(p_effective, CURRENT_TIMESTAMP), p_actor)
    RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION house_limits_insert(
    p_venue TEXT,
    p_token TEXT,
    p_ops INT,
    p_max NUMERIC,
    p_effective TIMESTAMPTZ,
    p_actor_a UUID,
    p_actor_b UUID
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
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    INSERT INTO house_limits (venue_id, token_ticker, orders_per_second, max_atoms, effective_at, actor_a, actor_b)
    VALUES (p_venue, p_token, p_ops, p_max, COALESCE(p_effective, CURRENT_TIMESTAMP), p_actor_a, p_actor_b)
    RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION house_beneficiary_insert(
    p_venue TEXT,
    p_address TEXT,
    p_actor_a UUID,
    p_actor_b UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
BEGIN
    IF p_actor_a = p_actor_b OR p_address IS NULL OR char_length(p_address) < 4 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    INSERT INTO house_beneficiaries (venue_id, address, actor_a, actor_b)
    VALUES (p_venue, p_address, p_actor_a, p_actor_b)
    RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION house_halt_clear(
    p_venue TEXT,
    p_actor_a UUID,
    p_actor_b UUID
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_halted BOOLEAN;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'reconciliation', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    SELECT house_trading_halted INTO v_halted FROM venue_controls WHERE venue_id = p_venue FOR UPDATE;
    IF NOT COALESCE(v_halted, FALSE) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF EXISTS (
        SELECT 1 FROM reconciliations r
        WHERE r.venue_id = p_venue AND r.book = 'house'
          AND r.id = (
              SELECT id FROM reconciliations
              WHERE venue_id = p_venue AND book = 'house' AND token_ticker = r.token_ticker
              ORDER BY id DESC LIMIT 1
          )
          AND NOT r.clean
    ) THEN
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    UPDATE venue_controls SET house_trading_halted = FALSE WHERE venue_id = p_venue;
END;
$$;

CREATE OR REPLACE FUNCTION filing_record(
    p_venue TEXT,
    p_month TEXT,
    p_report UUID,
    p_mof TEXT,
    p_mps TEXT,
    p_sbv TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_as_of TIMESTAMPTZ
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_latest UUID;
    v_hash BYTEA;
    v_id UUID;
    v_on_time BOOLEAN;
    v_deadline TIMESTAMPTZ;
    v_month DATE;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'compliance', NULL);
    IF p_mof IS NULL OR char_length(p_mof) < 4 OR p_mps IS NULL OR char_length(p_mps) < 4
       OR p_sbv IS NULL OR char_length(p_sbv) < 4 THEN
        RAISE EXCEPTION 'FILING_INCOMPLETE';
    END IF;
    v_month := (p_month || '-01')::date;
    SELECT id, content_sha256 INTO v_latest, v_hash
    FROM regulatory_reports
    WHERE venue_id = p_venue AND month = v_month
    ORDER BY version DESC
    LIMIT 1;
    IF v_latest IS NULL OR v_latest <> p_report THEN
        RAISE EXCEPTION 'FILING_STALE';
    END IF;
    v_deadline := ((v_month + INTERVAL '1 month' + INTERVAL '10 days')::timestamp AT TIME ZONE 'Asia/Ho_Chi_Minh');
    v_on_time := p_as_of < v_deadline;
    INSERT INTO regulatory_filings (
        venue_id, month, report_id, content_sha256, mof_ref, mps_ref, sbv_ref, as_of, on_time, actor_a, actor_b
    ) VALUES (
        p_venue, p_month, p_report, v_hash, p_mof, p_mps, p_sbv, p_as_of, v_on_time, p_actor_a, p_actor_b
    ) RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

DROP FUNCTION IF EXISTS sweep_request(TEXT, TEXT, NUMERIC, UUID, UUID);

CREATE OR REPLACE FUNCTION sweep_request(
    p_venue TEXT,
    p_kind TEXT,
    p_amount NUMERIC,
    p_actor_a UUID,
    p_actor_b UUID,
    p_pool TEXT DEFAULT 'client'
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_unswept NUMERIC;
    v_code TEXT;
BEGIN
    IF p_kind NOT IN ('fee', 'tax') OR p_amount IS NULL OR p_amount <= 0 OR p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_pool IS NULL OR p_pool NOT IN ('client', 'house') THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'reconciliation', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    PERFORM pg_advisory_xact_lock(hashtext(p_venue || ':sweep'));
    IF p_kind = 'fee' THEN
        IF p_pool = 'client' THEN
            SELECT COALESCE(SUM(credit - debit), 0) INTO v_unswept
            FROM ledger_entries
            WHERE venue_id = p_venue AND account = 'fee' AND token_ticker = 'VND';
            v_unswept := v_unswept - COALESCE((
                SELECT SUM(t.buyer_fee + t.buyer_vat + t.seller_fee + t.seller_vat)
                FROM trades t
                JOIN accounts buyer ON buyer.id = t.buyer_account_id
                JOIN markets m ON m.id = t.market_id
                WHERE m.venue_id = p_venue AND buyer.kind = 'house'
            ), 0);
        ELSE
            SELECT COALESCE(SUM(t.buyer_fee + t.buyer_vat + t.seller_fee + t.seller_vat), 0) INTO v_unswept
            FROM trades t
            JOIN accounts buyer ON buyer.id = t.buyer_account_id
            JOIN markets m ON m.id = t.market_id
            WHERE m.venue_id = p_venue AND buyer.kind = 'house';
        END IF;
    ELSE
        IF p_pool = 'client' THEN
            SELECT COALESCE(SUM(credit - debit), 0) INTO v_unswept
            FROM ledger_entries
            WHERE venue_id = p_venue AND account = 'tax' AND token_ticker = 'VND';
            v_unswept := v_unswept - COALESCE((
                SELECT SUM(t.tax_amount)
                FROM trades t
                JOIN accounts buyer ON buyer.id = t.buyer_account_id
                JOIN markets m ON m.id = t.market_id
                WHERE m.venue_id = p_venue AND buyer.kind = 'house'
            ), 0);
        ELSE
            SELECT COALESCE(SUM(t.tax_amount), 0) INTO v_unswept
            FROM trades t
            JOIN accounts buyer ON buyer.id = t.buyer_account_id
            JOIN markets m ON m.id = t.market_id
            WHERE m.venue_id = p_venue AND buyer.kind = 'house';
        END IF;
    END IF;
    v_unswept := v_unswept - COALESCE((
        SELECT SUM(s.amount) FROM sweep_requests s
        WHERE s.venue_id = p_venue AND s.kind = p_kind AND s.pool = p_pool
          AND s.status IN ('awaiting_bank', 'posted')
    ), 0);
    IF p_amount > v_unswept THEN
        RAISE EXCEPTION 'SWEEP_EXCEEDS';
    END IF;
    INSERT INTO sweep_requests (venue_id, kind, amount, reference, status, actor_a, actor_b, pool)
    VALUES (p_venue, p_kind, p_amount, 'sweep-' || gen_random_uuid()::text, 'awaiting_bank', p_actor_a, p_actor_b, p_pool)
    RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

DROP FUNCTION IF EXISTS incident_open(TEXT, TEXT, TEXT, BOOLEAN, TEXT, UUID);

CREATE OR REPLACE FUNCTION incident_open(
    p_venue TEXT,
    p_market TEXT,
    p_level TEXT,
    p_customer_impact BOOLEAN,
    p_reason TEXT,
    p_actor UUID,
    p_drill BOOLEAN DEFAULT FALSE,
    p_actor_b UUID DEFAULT NULL
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_status market_status;
    v_open INT;
BEGIN
    IF p_level NOT IN ('S1', 'S2', 'S3', 'S4') OR p_customer_impact IS NULL THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_reason IS NULL OR length(p_reason) = 0 OR length(p_reason) > 200 OR p_reason ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF COALESCE(p_drill, FALSE) THEN
        IF p_level NOT IN ('S2', 'S3') OR p_market IS NULL OR p_actor_b IS NULL OR p_actor = p_actor_b THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        PERFORM assert_staff(p_actor, p_venue, 'legal', NULL);
        PERFORM assert_staff(p_actor_b, p_venue, 'legal', NULL);
        SELECT status INTO v_status FROM markets WHERE id = p_market AND venue_id = p_venue;
        IF v_status IS DISTINCT FROM 'halt' THEN
            RAISE EXCEPTION 'DRILL_UNSAFE';
        END IF;
        SELECT COUNT(*) INTO v_open
        FROM orders o
        JOIN accounts a ON a.id = o.account_id
        WHERE o.market_id = p_market
          AND o.status IN ('pending', 'partially_filled')
          AND a.kind = 'customer';
        IF v_open > 0 THEN
            RAISE EXCEPTION 'DRILL_UNSAFE';
        END IF;
    ELSE
        PERFORM assert_staff(p_actor, p_venue, 'market', NULL);
    END IF;
    INSERT INTO incidents (venue_id, market_id, level, customer_impact, reason, actor_a, actor_b, drill)
    VALUES (p_venue, p_market, p_level, p_customer_impact, p_reason, p_actor, p_actor_b, COALESCE(p_drill, FALSE))
    RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION disclosure_publish(
    p_venue TEXT,
    p_kind TEXT,
    p_title TEXT,
    p_body TEXT,
    p_hash BYTEA,
    p_listing UUID,
    p_incident UUID,
    p_period TEXT,
    p_signed TIMESTAMPTZ,
    p_actor_a UUID,
    p_actor_b UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_drill BOOLEAN := FALSE;
BEGIN
    IF p_kind = 'knowledge' AND p_body IS NOT NULL AND p_body ~* '([0-9]+[[:space:]]*(bps|phí)|(bps|phí)[[:space:]]*[0-9]+)' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_kind IN ('listing', 'incident', 'abnormal') THEN
        IF p_actor_b IS NULL OR p_actor_a = p_actor_b THEN
            RAISE EXCEPTION 'SELF_APPROVAL';
        END IF;
        IF p_kind = 'listing' THEN
            PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
            PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
            IF p_listing IS NULL THEN
                RAISE EXCEPTION 'INVALID_PARAMETER';
            END IF;
        ELSE
            PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
            PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
            IF p_kind = 'incident' AND p_incident IS NULL THEN
                RAISE EXCEPTION 'INVALID_PARAMETER';
            END IF;
        END IF;
    ELSIF p_kind = 'knowledge' THEN
        PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    ELSIF p_kind = 'financial' THEN
        PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
        IF p_hash IS NULL OR p_period IS NULL OR p_signed IS NULL THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    ELSE
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_kind = 'incident' THEN
        SELECT drill INTO v_drill FROM incidents WHERE id = p_incident;
        v_drill := COALESCE(v_drill, FALSE);
        IF v_drill AND (p_title IS NULL OR p_title NOT LIKE 'Diễn tập:%') THEN
            RAISE EXCEPTION 'DRILL_LABEL';
        END IF;
    END IF;
    INSERT INTO disclosures (
        venue_id, kind, title, body, body_sha256, listing_notice_id, incident_id,
        period, signed_at, published_at, actor_a, actor_b, drill
    ) VALUES (
        p_venue, p_kind, p_title, p_body, p_hash, p_listing, p_incident,
        p_period, p_signed, CURRENT_TIMESTAMP, p_actor_a, p_actor_b, v_drill
    ) RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION apply_market_status(
    p_market TEXT,
    p_status market_status,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_market markets%ROWTYPE;
    v_staff staff_members%ROWTYPE;
    v_halter UUID;
    v_system BOOLEAN;
    v_open INT;
    v_pilot BOOLEAN;
BEGIN
    IF p_reason IS NULL OR length(p_reason) = 0 OR length(p_reason) > 200 OR p_reason ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_actor_b IS NOT NULL AND p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    SELECT * INTO v_market FROM markets WHERE id = p_market FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT * INTO v_staff FROM staff_members WHERE id = p_actor_a;
    IF NOT FOUND OR v_staff.venue_id <> v_market.venue_id THEN
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    v_system := v_staff.is_system;

    IF v_system THEN
        IF p_status <> 'halt' OR v_market.status NOT IN ('trading', 'post_only') THEN
            IF p_status = 'halt' AND v_market.status = 'halt' THEN
                RETURN;
            END IF;
            RAISE EXCEPTION 'FORBIDDEN';
        END IF;
    ELSE
        PERFORM assert_staff(p_actor_a, v_market.venue_id, 'market', NULL);
    END IF;

    IF v_market.status = 'trading' AND p_status = 'halt' AND p_actor_b IS NULL THEN
        NULL;
    ELSIF v_market.status = 'post_only' AND p_status = 'halt' AND v_system THEN
        NULL;
    ELSIF v_market.status = 'trading' AND p_status = 'post_only' AND p_actor_b IS NULL AND NOT v_system THEN
        NULL;
    ELSIF v_market.status = 'halt' AND p_status = 'trading' AND p_actor_b IS NULL AND NOT v_system THEN
        IF (SELECT trading_halted FROM venue_controls WHERE venue_id = v_market.venue_id) THEN
            RAISE EXCEPTION 'MARKET_NOT_TRADING';
        END IF;
        SELECT actor_a INTO v_halter
        FROM market_status_events
        WHERE market_id = p_market AND status = 'halt'
        ORDER BY id DESC
        LIMIT 1;
        IF v_halter = p_actor_a THEN
            RAISE EXCEPTION 'SELF_APPROVAL';
        END IF;
        PERFORM assert_market_disclosure(p_market);
    ELSIF v_market.status IN ('trading', 'halt') AND p_status = 'withdraw_only' AND p_actor_b IS NOT NULL THEN
        PERFORM assert_staff(p_actor_b, v_market.venue_id, 'market', NULL);
    ELSIF v_market.status = 'withdraw_only' AND p_status = 'delisted' AND p_actor_b IS NOT NULL THEN
        PERFORM assert_staff(p_actor_b, v_market.venue_id, 'market', NULL);
        SELECT COUNT(*) INTO v_open FROM orders
        WHERE market_id = p_market AND status IN ('pending', 'partially_filled');
        IF v_open > 0 THEN
            RAISE EXCEPTION 'OPEN_ORDERS';
        END IF;
    ELSIF v_market.status = 'pending_notice' AND p_status = 'trading' AND p_actor_b IS NOT NULL THEN
        SELECT pilot_open INTO v_pilot FROM venue_controls WHERE venue_id = v_market.venue_id;
        IF COALESCE(v_pilot, FALSE) THEN
            RAISE EXCEPTION 'USE_GO_LIVE';
        END IF;
        PERFORM assert_staff(p_actor_b, v_market.venue_id, 'market', NULL);
        IF v_market.venue_id = 'vn' THEN
            IF NOT EXISTS (SELECT 1 FROM listing_notices WHERE market_id = p_market) THEN
                RAISE EXCEPTION 'LISTING_INCOMPLETE';
            END IF;
            IF (
                SELECT COUNT(DISTINCT f.agency)
                FROM listing_filings f
                JOIN listing_notices n ON n.id = f.notice_id
                WHERE n.market_id = p_market
                  AND f.agency IN ('mof', 'mps', 'sbv')
                  AND char_length(f.reference) > 0
                  AND f.body_sha256 IS NOT NULL
            ) < 3 THEN
                RAISE EXCEPTION 'LISTING_INCOMPLETE';
            END IF;
            IF NOT EXISTS (
                SELECT 1
                FROM disclosures d
                JOIN listing_notices n ON n.id = d.listing_notice_id
                WHERE n.market_id = p_market
                  AND d.kind = 'listing'
                  AND d.published_at IS NOT NULL
            ) THEN
                RAISE EXCEPTION 'LISTING_INCOMPLETE';
            END IF;
        END IF;
    ELSE
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    UPDATE markets SET status = p_status WHERE id = p_market;
    INSERT INTO market_status_events (market_id, status, reason, actor_a, actor_b)
    VALUES (p_market, p_status, p_reason, p_actor_a, p_actor_b);
END;
$$;

DO $$
BEGIN
    REVOKE UPDATE, DELETE ON
        operating_authorizations, drill_runs, market_risk, go_live_events,
        house_limits, house_beneficiaries, daily_closes, regulatory_filings, pool_transfers
        FROM exchange_app, exchange_ops;
    GRANT SELECT, INSERT ON
        operating_authorizations, drill_runs, market_risk, go_live_events,
        house_limits, house_beneficiaries, daily_closes, regulatory_filings,
        pool_transfers, pool_positions, house_deposit_refs
        TO exchange_app, exchange_ops;
    GRANT SELECT ON pool_positions TO exchange_app, exchange_ops;
    REVOKE INSERT, UPDATE, DELETE ON pool_positions FROM exchange_ops;
    GRANT EXECUTE ON FUNCTION
        authorization_record(TEXT, UUID, UUID, TEXT, DATE, TEXT, TEXT, TEXT, TEXT, TEXT, TEXT, BOOLEAN),
        drill_record(TEXT, TEXT, TEXT, INT, INT, TEXT, TEXT, BOOLEAN, UUID, UUID),
        pilot_arm(TEXT, UUID, UUID, BOOLEAN, BOOLEAN),
        pilot_missing(TEXT, BOOLEAN),
        house_enable_flag(TEXT),
        market_risk_insert(TEXT, INT, TIMESTAMPTZ, UUID),
        house_limits_insert(TEXT, TEXT, INT, NUMERIC, TIMESTAMPTZ, UUID, UUID),
        house_beneficiary_insert(TEXT, TEXT, UUID, UUID),
        house_halt_clear(TEXT, UUID, UUID),
        filing_record(TEXT, TEXT, UUID, TEXT, TEXT, TEXT, UUID, UUID, TIMESTAMPTZ),
        sweep_request(TEXT, TEXT, NUMERIC, UUID, UUID, TEXT),
        incident_open(TEXT, TEXT, TEXT, BOOLEAN, TEXT, UUID, BOOLEAN, UUID)
        TO exchange_ops, exchange_app;
    REVOKE UPDATE ON venue_controls FROM exchange_app, exchange_ops;
    GRANT UPDATE (user_bots_enabled) ON venue_controls TO exchange_app, exchange_ops;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping phase E grants';
END $$;
