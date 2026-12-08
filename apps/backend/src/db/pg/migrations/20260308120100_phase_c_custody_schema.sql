-- no-transaction
-- Phase C: custody, deposits, withdrawals, VND fiat (spec 03-giai-doan-c.md section 14).
-- Not wrapped in one transaction: the ledger_account values were committed by the prior
-- migration, and CREATE ROLE / grants follow the phase A and B pattern.

-- ============================================================================
-- System staff, one per venue. Used for reorg restrictions and recon halts, never to approve.
-- ============================================================================

ALTER TABLE staff_members ADD COLUMN is_system BOOLEAN NOT NULL DEFAULT FALSE;
CREATE UNIQUE INDEX staff_members_one_system ON staff_members (venue_id) WHERE is_system;

INSERT INTO staff_members (venue_id, display_name, subject_account_id, is_system)
SELECT v.id, 'system', NULL, TRUE
FROM venues v
WHERE NOT EXISTS (SELECT 1 FROM staff_members s WHERE s.venue_id = v.id AND s.is_system);

CREATE OR REPLACE FUNCTION account_status_events_no_system_approval()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.status = 'approved'
        AND EXISTS (SELECT 1 FROM staff_members WHERE id = NEW.actor_staff_id AND is_system) THEN
        RAISE EXCEPTION 'FORBIDDEN';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER account_status_events_no_system_approval
BEFORE INSERT ON account_status_events
FOR EACH ROW
EXECUTE PROCEDURE account_status_events_no_system_approval();

-- ============================================================================
-- Types
-- ============================================================================

CREATE TYPE wallet_tier AS ENUM ('hot', 'warm', 'cold', 'treasury');
CREATE TYPE chain_transfer_status AS ENUM (
    'review', 'seen', 'held', 'credited', 'reversed'
);
CREATE TYPE withdrawal_status AS ENUM (
    'requested', 'awaiting_approval', 'needs_liquidity', 'needs_cold',
    'approved', 'signed', 'broadcast', 'final', 'dead', 'cancelled', 'rejected'
);
CREATE TYPE bank_purpose AS ENUM ('client', 'fee_tax', 'house');

-- ============================================================================
-- Assets, wallets, block sources
-- ============================================================================

CREATE TABLE asset_policies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    confirmations_credit INT NOT NULL CHECK (confirmations_credit > 0),
    confirmations_final INT NOT NULL,
    dust_atoms NUMERIC(39, 0) NOT NULL CHECK (dust_atoms >= 0),
    min_withdrawal_atoms NUMERIC(39, 0) NOT NULL CHECK (min_withdrawal_atoms > 0),
    gas_atoms NUMERIC(39, 0) NOT NULL CHECK (gas_atoms >= 0),
    hot_per_tx NUMERIC(39, 0) NOT NULL CHECK (hot_per_tx > 0),
    hot_daily NUMERIC(39, 0) NOT NULL CHECK (hot_daily >= hot_per_tx),
    warm_per_tx NUMERIC(39, 0) NOT NULL CHECK (warm_per_tx >= hot_per_tx),
    warm_daily NUMERIC(39, 0) NOT NULL CHECK (warm_daily >= warm_per_tx),
    account_per_tx NUMERIC(39, 0) NOT NULL CHECK (account_per_tx > 0),
    account_daily NUMERIC(39, 0) NOT NULL CHECK (account_daily >= account_per_tx),
    recon_tolerance_atoms NUMERIC(39, 0) NOT NULL DEFAULT 0 CHECK (recon_tolerance_atoms >= 0),
    recon_max_age_seconds INT NOT NULL DEFAULT 3600 CHECK (recon_max_age_seconds > 0),
    requires_memo BOOLEAN NOT NULL DEFAULT FALSE,
    address_pattern TEXT NOT NULL,
    min_sources INT NOT NULL DEFAULT 2 CHECK (min_sources >= 2),
    announced_at TIMESTAMPTZ NOT NULL,
    effective_at TIMESTAMPTZ NOT NULL,
    opening BOOLEAN NOT NULL DEFAULT FALSE,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    CHECK (confirmations_final >= confirmations_credit),
    UNIQUE (venue_id, token_ticker, effective_at)
);

CREATE UNIQUE INDEX asset_policies_one_opening
    ON asset_policies (venue_id, token_ticker) WHERE opening;

CREATE OR REPLACE FUNCTION asset_policies_notice()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_prev asset_policies%ROWTYPE;
BEGIN
    IF NEW.venue_id = 'vn' AND NEW.token_ticker = 'VND' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT * INTO v_prev
    FROM asset_policies
    WHERE venue_id = NEW.venue_id
      AND token_ticker = NEW.token_ticker
      AND effective_at < NEW.effective_at
    ORDER BY effective_at DESC
    LIMIT 1;
    IF NOT FOUND THEN
        IF NOT NEW.opening AND NEW.effective_at < NEW.announced_at + INTERVAL '30 days' THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.opening THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF (NEW.dust_atoms <> v_prev.dust_atoms OR NEW.min_withdrawal_atoms <> v_prev.min_withdrawal_atoms)
        AND NEW.effective_at < NEW.announced_at + INTERVAL '30 days' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER asset_policies_notice
BEFORE INSERT ON asset_policies
FOR EACH ROW
EXECUTE PROCEDURE asset_policies_notice();

CREATE TABLE asset_controls (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    withdrawals_enabled BOOLEAN NOT NULL,
    credits_enabled BOOLEAN NOT NULL,
    PRIMARY KEY (venue_id, token_ticker)
);

CREATE TABLE halt_events (
    id BIGSERIAL PRIMARY KEY,
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    withdrawals_enabled BOOLEAN NOT NULL,
    credits_enabled BOOLEAN NOT NULL,
    reason TEXT NOT NULL,
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE chain_sources (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    name TEXT NOT NULL,
    UNIQUE (venue_id, token_ticker, name)
);

-- What each source reports about its own chain, insert only. The latest row per
-- (source, height) is the block hash the source currently has at that height; the latest
-- tip row is its current tip. Adapters (and the sim) write these; nothing else does.
CREATE TABLE chain_source_blocks (
    id BIGSERIAL PRIMARY KEY,
    source_id UUID NOT NULL REFERENCES chain_sources (id),
    height INT NOT NULL CHECK (height >= 0),
    block_hash TEXT NOT NULL,
    seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX chain_source_blocks_current ON chain_source_blocks (source_id, height, id DESC);

CREATE TABLE chain_source_tips (
    id BIGSERIAL PRIMARY KEY,
    source_id UUID NOT NULL REFERENCES chain_sources (id),
    tip_height INT NOT NULL CHECK (tip_height >= 0),
    seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX chain_source_tips_current ON chain_source_tips (source_id, id DESC);

CREATE TABLE custody_addresses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    tier wallet_tier NOT NULL,
    address TEXT NOT NULL,
    account_id UUID REFERENCES accounts (id),
    memo TEXT,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, token_ticker, address)
);

CREATE UNIQUE INDEX custody_addresses_one_active_deposit
    ON custody_addresses (venue_id, token_ticker, account_id)
    WHERE account_id IS NOT NULL AND active;

CREATE OR REPLACE FUNCTION custody_addresses_owner()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.venue_id = 'vn' AND NEW.token_ticker = 'VND' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF NEW.account_id IS NOT NULL THEN
        IF NEW.tier <> 'hot' THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF NOT EXISTS (SELECT 1 FROM accounts WHERE id = NEW.account_id AND venue_id = NEW.venue_id) THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER custody_addresses_owner
BEFORE INSERT OR UPDATE ON custody_addresses
FOR EACH ROW
EXECUTE PROCEDURE custody_addresses_owner();

CREATE TABLE chain_observations (
    id BIGSERIAL PRIMARY KEY,
    source_id UUID NOT NULL REFERENCES chain_sources (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    tx_hash TEXT NOT NULL,
    output_index INT NOT NULL CHECK (output_index >= 0),
    block_hash TEXT NOT NULL,
    block_height INT NOT NULL CHECK (block_height >= 0),
    address TEXT NOT NULL,
    memo TEXT,
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    tip_height INT NOT NULL,
    seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (source_id, tx_hash, output_index)
);
CREATE INDEX chain_observations_tx ON chain_observations (token_ticker, tx_hash, output_index);

-- Value leaving a custody address, as a source reports it. `amount` includes the network fee.
CREATE TABLE chain_spends (
    id BIGSERIAL PRIMARY KEY,
    source_id UUID NOT NULL REFERENCES chain_sources (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    tx_hash TEXT NOT NULL,
    address TEXT NOT NULL,
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    block_hash TEXT NOT NULL,
    block_height INT NOT NULL CHECK (block_height >= 0),
    seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (source_id, tx_hash, address)
);

CREATE TABLE chain_transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    tx_hash TEXT NOT NULL,
    output_index INT NOT NULL,
    account_id UUID REFERENCES accounts (id),
    address TEXT NOT NULL,
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    status chain_transfer_status NOT NULL,
    hold_reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, tx_hash, output_index)
);
CREATE INDEX chain_transfers_account ON chain_transfers (account_id, created_at);

-- ============================================================================
-- Withdrawals
-- ============================================================================

CREATE TABLE withdrawal_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    destination TEXT NOT NULL,
    status withdrawal_status NOT NULL,
    tier wallet_tier,
    command_id UUID NOT NULL,
    device_id UUID REFERENCES devices (id),
    client_ip TEXT,
    purpose TEXT,
    approver_a UUID REFERENCES staff_members (id),
    approver_b UUID REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, command_id),
    CHECK (approver_a IS NULL OR approver_b IS NULL OR approver_a <> approver_b),
    CHECK (tier IS NULL OR tier IN ('hot', 'warm', 'cold'))
);
CREATE INDEX withdrawal_requests_account ON withdrawal_requests (account_id, created_at);
CREATE INDEX withdrawal_requests_status ON withdrawal_requests (venue_id, token_ticker, status);

CREATE TABLE withdrawal_attempts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    withdrawal_id UUID NOT NULL REFERENCES withdrawal_requests (id),
    nonce BIGINT NOT NULL,
    tx_body BYTEA,
    tx_hash TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (withdrawal_id, nonce),
    UNIQUE (tx_hash)
);

CREATE TABLE withdrawal_signatures (
    attempt_id UUID PRIMARY KEY REFERENCES withdrawal_attempts (id),
    signature BYTEA NOT NULL,
    signed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE transfer_parties (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    withdrawal_id UUID NOT NULL REFERENCES withdrawal_requests (id),
    role TEXT NOT NULL CHECK (role IN ('originator', 'beneficiary')),
    ciphertext BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (withdrawal_id, role)
);

CREATE TABLE address_screenings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    address TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    list_name TEXT NOT NULL,
    list_version TEXT NOT NULL,
    outcome screening_outcome NOT NULL,
    decided_by UUID NOT NULL REFERENCES staff_members (id)
);
CREATE INDEX address_screenings_lookup ON address_screenings (venue_id, token_ticker, address, at DESC);

-- `tx_body` holds the signed body until `custodyd` broadcasts it and records `tx_hash`.
CREATE TABLE wallet_transfers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    from_address_id UUID NOT NULL REFERENCES custody_addresses (id),
    to_address_id UUID NOT NULL REFERENCES custody_addresses (id),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    approver_a UUID NOT NULL REFERENCES staff_members (id),
    approver_b UUID NOT NULL REFERENCES staff_members (id),
    tx_body BYTEA,
    tx_hash TEXT UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (approver_a <> approver_b),
    CHECK (from_address_id <> to_address_id)
);

CREATE OR REPLACE FUNCTION wallet_transfers_rules()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM custody_addresses
        WHERE id = NEW.from_address_id AND venue_id = NEW.venue_id AND token_ticker = NEW.token_ticker
    ) OR NOT EXISTS (
        SELECT 1 FROM custody_addresses
        WHERE id = NEW.to_address_id AND venue_id = NEW.venue_id AND token_ticker = NEW.token_ticker
    ) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF EXISTS (
        SELECT 1 FROM staff_members
        WHERE id IN (NEW.approver_a, NEW.approver_b) AND (is_system OR venue_id <> NEW.venue_id)
    ) THEN
        RAISE EXCEPTION 'FORBIDDEN';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER wallet_transfers_rules
BEFORE INSERT ON wallet_transfers
FOR EACH ROW
EXECUTE PROCEDURE wallet_transfers_rules();

-- ============================================================================
-- VND gateway
-- ============================================================================

CREATE TABLE venue_bank_accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    purpose bank_purpose NOT NULL,
    account_ciphertext BYTEA NOT NULL,
    account_hmac BYTEA NOT NULL,
    UNIQUE (venue_id, purpose),
    UNIQUE (venue_id, account_hmac)
);

CREATE TABLE client_bank_accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    kind TEXT NOT NULL CHECK (kind IN ('linked', 'dedicated')),
    account_ciphertext BYTEA NOT NULL,
    account_hmac BYTEA NOT NULL,
    name_hmac BYTEA NOT NULL,
    bank_code TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, account_hmac)
);

CREATE UNIQUE INDEX client_bank_one_dedicated
    ON client_bank_accounts (account_id) WHERE kind = 'dedicated';

CREATE TABLE payment_references (
    account_id UUID PRIMARY KEY REFERENCES accounts (id),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    code TEXT NOT NULL,
    UNIQUE (venue_id, code)
);

CREATE TABLE bank_statement_lines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_bank_account_id UUID NOT NULL REFERENCES venue_bank_accounts (id),
    bank_ref TEXT NOT NULL,
    amount NUMERIC(39, 0) NOT NULL CHECK (amount <> 0),
    narrative TEXT NOT NULL,
    counterparty_account_hmac BYTEA,
    counterparty_name_hmac BYTEA,
    reported_balance NUMERIC(39, 0),
    status TEXT NOT NULL CHECK (status IN ('imported', 'unmatched', 'credited', 'settled', 'rejected')),
    imported_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_bank_account_id, bank_ref)
);

CREATE TABLE payment_instructions (
    withdrawal_id UUID PRIMARY KEY REFERENCES withdrawal_requests (id),
    reference_code TEXT NOT NULL,
    purpose TEXT NOT NULL CHECK (char_length(purpose) BETWEEN 1 AND 140),
    destination_account_hmac BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE fiat_exceptions (
    id BIGSERIAL PRIMARY KEY,
    withdrawal_id UUID REFERENCES withdrawal_requests (id),
    statement_line_id UUID REFERENCES bank_statement_lines (id),
    reason TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- Reconciliation, beneficiary threshold, prices
-- ============================================================================

CREATE TABLE reconciliations (
    id BIGSERIAL PRIMARY KEY,
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    chain_or_bank_balance NUMERIC(39, 0) NOT NULL,
    custody_or_bank_net NUMERIC(39, 0) NOT NULL,
    claim_gap NUMERIC(39, 0) NOT NULL,
    clean BOOLEAN NOT NULL,
    reason TEXT,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX reconciliations_latest ON reconciliations (venue_id, token_ticker, id DESC);

CREATE TABLE compliance_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    travel_rule_usd_cents INT NOT NULL CHECK (travel_rule_usd_cents > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);

INSERT INTO compliance_parameters (venue_id, travel_rule_usd_cents, effective_at)
VALUES ('vn', 100000, TIMESTAMPTZ '2000-01-01 00:00:00+00')
ON CONFLICT DO NOTHING;

CREATE TABLE fx_rates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    pair TEXT NOT NULL CHECK (pair = 'USDVND'),
    vnd_per_usd_numerator NUMERIC(39, 0) NOT NULL CHECK (vnd_per_usd_numerator > 0),
    vnd_per_usd_denominator NUMERIC(39, 0) NOT NULL CHECK (vnd_per_usd_denominator > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, pair, effective_at)
);

CREATE TABLE price_marks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    vnd_numerator NUMERIC(39, 0) NOT NULL CHECK (vnd_numerator > 0),
    vnd_denominator NUMERIC(39, 0) NOT NULL CHECK (vnd_denominator > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    UNIQUE (venue_id, token_ticker, effective_at)
);

-- ============================================================================
-- Ledger: owner rules, references, projection column
-- ============================================================================

ALTER TABLE ledger_entries
    ADD COLUMN chain_transfer_id UUID REFERENCES chain_transfers (id),
    ADD COLUMN withdrawal_id UUID REFERENCES withdrawal_requests (id),
    ADD COLUMN statement_line_id UUID REFERENCES bank_statement_lines (id);

CREATE INDEX ledger_entries_chain_transfer ON ledger_entries (chain_transfer_id) WHERE chain_transfer_id IS NOT NULL;
CREATE INDEX ledger_entries_withdrawal ON ledger_entries (withdrawal_id) WHERE withdrawal_id IS NOT NULL;
CREATE INDEX ledger_entries_statement_line ON ledger_entries (statement_line_id) WHERE statement_line_id IS NOT NULL;

ALTER TABLE ledger_entries DROP CONSTRAINT IF EXISTS ledger_entries_account_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_account_check CHECK (
    (account IN ('client_available', 'client_locked', 'withdrawal_broadcast', 'shortfall')
        AND owner_account_id IS NOT NULL)
    OR account = 'suspense'
    OR (account IN ('client_custody', 'operating_float', 'network_fee', 'bank_client', 'fee', 'tax', 'opening')
        AND owner_account_id IS NULL)
);
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_token_check CHECK (
    (account NOT IN ('client_custody', 'withdrawal_broadcast', 'network_fee') OR token_ticker <> 'VND')
    AND (account <> 'bank_client' OR token_ticker = 'VND')
);
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_one_reference CHECK (
    num_nonnulls(trade_id, chain_transfer_id, withdrawal_id, statement_line_id) <= 1
);

ALTER TABLE balance_projections
    ADD COLUMN withdrawing NUMERIC(39, 0) NOT NULL DEFAULT 0 CHECK (withdrawing >= 0);

-- ============================================================================
-- Tax lots opened by a deposit (spec 5.6)
-- ============================================================================

ALTER TABLE tax_lots
    ADD COLUMN source TEXT NOT NULL DEFAULT 'trade' CHECK (source IN ('trade', 'deposit')),
    ADD COLUMN opened_by_deposit_id UUID UNIQUE REFERENCES chain_transfers (id);
ALTER TABLE tax_lots ALTER COLUMN opened_by_trade_id DROP NOT NULL;
ALTER TABLE tax_lots ALTER COLUMN original_cost_quote DROP NOT NULL;
ALTER TABLE tax_lots ALTER COLUMN cost_remaining DROP NOT NULL;
ALTER TABLE tax_lots ADD CONSTRAINT tax_lots_one_opener CHECK (
    num_nonnulls(opened_by_trade_id, opened_by_deposit_id) = 1
);
ALTER TABLE tax_lots ADD CONSTRAINT tax_lots_source_opener CHECK (
    (source = 'trade') = (opened_by_trade_id IS NOT NULL)
);
ALTER TABLE tax_lots ADD CONSTRAINT tax_lots_cost_known_for_trades CHECK (
    source = 'deposit' OR (original_cost_quote IS NOT NULL AND cost_remaining IS NOT NULL)
);

DO $$
DECLARE
    constraint_name TEXT;
BEGIN
    FOR constraint_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'tax_lot_disposals'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) ILIKE '%open_lot_id IS NULL%'
    LOOP
        EXECUTE format('ALTER TABLE tax_lot_disposals DROP CONSTRAINT %I', constraint_name);
    END LOOP;
END $$;

ALTER TABLE tax_lot_disposals ADD CONSTRAINT tax_lot_disposals_cost_needs_lot CHECK (
    open_lot_id IS NOT NULL OR cost_quote IS NULL
);

-- ============================================================================
-- Gate functions. Flags on asset_controls change only through these.
-- ============================================================================

CREATE OR REPLACE FUNCTION system_staff_id(p_venue_id TEXT)
RETURNS UUID
LANGUAGE sql
STABLE
AS $$
    SELECT id FROM staff_members WHERE venue_id = p_venue_id AND is_system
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
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    INSERT INTO asset_controls (venue_id, token_ticker, withdrawals_enabled, credits_enabled)
    VALUES (p_venue_id, p_token, TRUE, TRUE);
    INSERT INTO halt_events (venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id)
    VALUES (p_venue_id, p_token, TRUE, TRUE, 'custody_enabled', p_actor);
END;
$$;

CREATE OR REPLACE FUNCTION enable_fiat(p_venue_id TEXT, p_actor UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_staff staff_members%ROWTYPE;
    v_controls asset_controls%ROWTYPE;
BEGIN
    SELECT * INTO v_staff FROM staff_members WHERE id = p_actor;
    IF NOT FOUND OR v_staff.venue_id <> p_venue_id OR v_staff.is_system THEN
        RAISE EXCEPTION 'FORBIDDEN';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = 'VND') THEN
        RAISE EXCEPTION 'FIAT_INCOMPLETE';
    END IF;
    IF (SELECT COUNT(DISTINCT purpose) FROM venue_bank_accounts WHERE venue_id = p_venue_id) < 3 THEN
        RAISE EXCEPTION 'FIAT_INCOMPLETE';
    END IF;
    SELECT * INTO v_controls
    FROM asset_controls
    WHERE venue_id = p_venue_id AND token_ticker = 'VND'
    FOR UPDATE;
    IF FOUND THEN
        IF v_controls.withdrawals_enabled AND v_controls.credits_enabled THEN
            RETURN;
        END IF;
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    INSERT INTO asset_controls (venue_id, token_ticker, withdrawals_enabled, credits_enabled)
    VALUES (p_venue_id, 'VND', TRUE, TRUE);
    INSERT INTO halt_events (venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id)
    VALUES (p_venue_id, 'VND', TRUE, TRUE, 'fiat_enabled', p_actor);
END;
$$;

-- Automatic halt by reconciliation or reorg. Always closes withdrawals; closes credits when asked.
-- Never opens anything.
CREATE OR REPLACE FUNCTION record_halt(p_venue_id TEXT, p_token TEXT, p_halt_credits BOOLEAN, p_reason TEXT)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_controls asset_controls%ROWTYPE;
BEGIN
    SELECT * INTO v_controls
    FROM asset_controls
    WHERE venue_id = p_venue_id AND token_ticker = p_token
    FOR UPDATE;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    UPDATE asset_controls
    SET withdrawals_enabled = FALSE,
        credits_enabled = credits_enabled AND NOT p_halt_credits
    WHERE venue_id = p_venue_id AND token_ticker = p_token
    RETURNING * INTO v_controls;
    INSERT INTO halt_events (venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id)
    VALUES (p_venue_id, p_token, v_controls.withdrawals_enabled, v_controls.credits_enabled, p_reason,
            system_staff_id(p_venue_id));
END;
$$;

CREATE OR REPLACE FUNCTION halt_clear(p_venue_id TEXT, p_token TEXT, p_actor UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_staff staff_members%ROWTYPE;
    v_controls asset_controls%ROWTYPE;
    v_recon reconciliations%ROWTYPE;
    v_halted_at TIMESTAMPTZ;
BEGIN
    SELECT * INTO v_staff FROM staff_members WHERE id = p_actor;
    IF NOT FOUND OR v_staff.venue_id <> p_venue_id OR v_staff.is_system THEN
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    SELECT * INTO v_controls
    FROM asset_controls
    WHERE venue_id = p_venue_id AND token_ticker = p_token
    FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    SELECT * INTO v_recon
    FROM reconciliations
    WHERE venue_id = p_venue_id AND token_ticker = p_token
    ORDER BY id DESC
    LIMIT 1;
    IF NOT FOUND OR NOT v_recon.clean THEN
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    SELECT at INTO v_halted_at
    FROM halt_events
    WHERE venue_id = p_venue_id AND token_ticker = p_token
      AND NOT (withdrawals_enabled AND credits_enabled)
    ORDER BY id DESC
    LIMIT 1;
    IF v_halted_at IS NOT NULL AND v_recon.at <= v_halted_at THEN
        RAISE EXCEPTION 'RECON_HALT';
    END IF;
    UPDATE asset_controls
    SET withdrawals_enabled = TRUE, credits_enabled = TRUE
    WHERE venue_id = p_venue_id AND token_ticker = p_token;
    INSERT INTO halt_events (venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id)
    VALUES (p_venue_id, p_token, TRUE, TRUE, 'halt_clear', p_actor);
END;
$$;

-- Two-person rule for warm withdrawals (spec 12). One call fills one free approver slot.
CREATE OR REPLACE FUNCTION approve_withdrawal(p_withdrawal_id UUID, p_actor UUID)
RETURNS withdrawal_status
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_request withdrawal_requests%ROWTYPE;
    v_staff staff_members%ROWTYPE;
BEGIN
    SELECT * INTO v_request FROM withdrawal_requests WHERE id = p_withdrawal_id FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT * INTO v_staff FROM staff_members WHERE id = p_actor;
    IF NOT FOUND OR v_staff.venue_id <> v_request.venue_id THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_staff.is_system THEN
        RAISE EXCEPTION 'FORBIDDEN';
    END IF;
    IF v_staff.subject_account_id IS NOT NULL AND v_staff.subject_account_id = v_request.account_id THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    IF p_actor = v_request.approver_a OR p_actor = v_request.approver_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    IF v_request.status <> 'awaiting_approval' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_request.approver_a IS NULL THEN
        UPDATE withdrawal_requests SET approver_a = p_actor WHERE id = p_withdrawal_id
        RETURNING * INTO v_request;
    ELSE
        UPDATE withdrawal_requests SET approver_b = p_actor, status = 'approved' WHERE id = p_withdrawal_id
        RETURNING * INTO v_request;
    END IF;
    INSERT INTO audit_log (actor_account_id, action, detail)
    VALUES (
        NULL,
        'withdrawal_approval',
        jsonb_build_object('withdrawal_id', p_withdrawal_id, 'staff_id', p_actor, 'status', v_request.status::text)
    );
    RETURN v_request.status;
END;
$$;

-- ============================================================================
-- Roles (spec 13). Skipped quietly where the migration role cannot manage roles.
-- ============================================================================

DO $$
BEGIN
    BEGIN
        CREATE ROLE exchange_custody NOLOGIN;
    EXCEPTION
        WHEN duplicate_object THEN NULL;
        WHEN insufficient_privilege THEN RAISE NOTICE 'skipping exchange_custody role creation';
    END;
    BEGIN
        CREATE ROLE exchange_fiat NOLOGIN;
    EXCEPTION
        WHEN duplicate_object THEN NULL;
        WHEN insufficient_privilege THEN RAISE NOTICE 'skipping exchange_fiat role creation';
    END;
    BEGIN
        CREATE ROLE exchange_signer NOLOGIN;
    EXCEPTION
        WHEN duplicate_object THEN NULL;
        WHEN insufficient_privilege THEN RAISE NOTICE 'skipping exchange_signer role creation';
    END;
END $$;

DO $$
BEGIN
    GRANT SELECT ON asset_policies, asset_controls, halt_events, chain_sources, chain_source_blocks,
        chain_source_tips, custody_addresses, chain_observations, chain_spends, chain_transfers,
        withdrawal_requests, withdrawal_attempts, withdrawal_signatures, transfer_parties,
        address_screenings, wallet_transfers, venue_bank_accounts, client_bank_accounts,
        payment_references, bank_statement_lines, payment_instructions, fiat_exceptions,
        reconciliations, compliance_parameters, fx_rates, price_marks
        TO exchange_app, exchange_custody, exchange_fiat;
    GRANT INSERT ON withdrawal_requests, transfer_parties, payment_instructions, client_bank_accounts,
        payment_references, custody_addresses TO exchange_app;
    GRANT UPDATE (status, tier) ON withdrawal_requests TO exchange_app;

    GRANT SELECT, INSERT ON ledger_entries, audit_log TO exchange_custody, exchange_fiat;
    GRANT SELECT, INSERT, UPDATE ON balance_projections TO exchange_custody, exchange_fiat;
    GRANT SELECT ON accounts, tokens, venues, staff_members, parties, party_attributes TO exchange_custody, exchange_fiat;
    GRANT INSERT ON chain_observations, chain_spends, chain_source_blocks, chain_source_tips,
        chain_transfers, reconciliations, halt_events, tax_lots TO exchange_custody;
    GRANT UPDATE (status, account_id, hold_reason) ON chain_transfers TO exchange_custody;
    GRANT UPDATE (status) ON withdrawal_requests TO exchange_custody;
    GRANT UPDATE (tx_hash) ON withdrawal_attempts, wallet_transfers TO exchange_custody;
    GRANT EXECUTE ON FUNCTION record_halt(TEXT, TEXT, BOOLEAN, TEXT) TO exchange_custody, exchange_fiat;
    GRANT EXECUTE ON FUNCTION apply_account_status(UUID, account_status, UUID, TEXT) TO exchange_custody;

    GRANT INSERT ON bank_statement_lines, fiat_exceptions, reconciliations, halt_events TO exchange_fiat;
    GRANT UPDATE (status) ON withdrawal_requests TO exchange_fiat;

    GRANT SELECT ON withdrawal_requests, withdrawal_attempts, withdrawal_signatures, asset_policies,
        asset_controls, reconciliations, custody_addresses, wallet_transfers, staff_members TO exchange_signer;
    GRANT INSERT ON withdrawal_signatures, withdrawal_attempts TO exchange_signer;
    GRANT UPDATE (status, tier) ON withdrawal_requests TO exchange_signer;
    GRANT UPDATE (tx_body) ON wallet_transfers TO exchange_signer;

    REVOKE UPDATE, DELETE ON ledger_entries, audit_log, chain_observations, bank_statement_lines, reconciliations
        FROM exchange_app, exchange_custody, exchange_fiat, exchange_signer;
    REVOKE UPDATE ON asset_policies, compliance_parameters, fx_rates, price_marks, halt_events,
        transfer_parties, address_screenings FROM exchange_app;
    GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO exchange_custody, exchange_fiat;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping phase C grants';
END $$;
