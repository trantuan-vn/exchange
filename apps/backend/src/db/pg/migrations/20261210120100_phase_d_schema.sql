-- no-transaction
-- Phase D: operations portal, dual control, surveillance, disclosures (spec 04 mục 17).

CREATE TYPE staff_role AS ENUM (
    'kyc', 'withdrawals', 'market', 'reconciliation',
    'compliance', 'engineering', 'legal', 'support'
);

ALTER TABLE staff_members
    ADD COLUMN signing_address TEXT,
    ADD COLUMN disabled_at TIMESTAMPTZ;

CREATE UNIQUE INDEX staff_signing_address
    ON staff_members (venue_id, signing_address)
    WHERE signing_address IS NOT NULL;

CREATE TABLE staff_role_events (
    id BIGSERIAL PRIMARY KEY,
    staff_id UUID NOT NULL REFERENCES staff_members (id),
    role staff_role NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('grant', 'revoke')),
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_b IS NULL OR actor_a <> actor_b)
);

CREATE TABLE staff_sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    staff_id UUID NOT NULL REFERENCES staff_members (id),
    token_hash BYTEA NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    expires_at TIMESTAMPTZ NOT NULL,
    ip TEXT
);

CREATE TABLE staff_auth_nonces (
    nonce TEXT PRIMARY KEY,
    staff_id UUID NOT NULL REFERENCES staff_members (id),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE venue_controls (
    venue_id TEXT PRIMARY KEY REFERENCES venues (id),
    trading_halted BOOLEAN NOT NULL DEFAULT FALSE,
    issuance_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    house_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    halt_incident_id UUID,
    CHECK (NOT issuance_enabled),
    CHECK (NOT house_enabled)
);

ALTER TABLE accounts
    ADD COLUMN close_only BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE account_status_events
    ADD COLUMN actor_staff_id_b UUID REFERENCES staff_members (id);

ALTER TABLE audit_log
    ADD COLUMN actor_staff_id UUID REFERENCES staff_members (id);

ALTER TABLE chain_observations
    ADD COLUMN counterparty_address TEXT;

CREATE TABLE market_status_events (
    id BIGSERIAL PRIMARY KEY,
    market_id TEXT NOT NULL REFERENCES markets (id),
    status market_status NOT NULL,
    reason TEXT NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_b IS NULL OR actor_a <> actor_b)
);

CREATE TABLE circuit_breakers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    market_id TEXT NOT NULL REFERENCES markets (id),
    band_bps INT NOT NULL CHECK (band_bps BETWEEN 1 AND 10000),
    window_seconds INT NOT NULL CHECK (window_seconds > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    UNIQUE (market_id, effective_at)
);

CREATE TABLE cancel_batches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    market_id TEXT NOT NULL REFERENCES markets (id),
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE listing_filings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    notice_id UUID NOT NULL REFERENCES listing_notices (id),
    agency TEXT NOT NULL CHECK (agency IN ('mof', 'mps', 'sbv')),
    reference TEXT NOT NULL,
    body_sha256 BYTEA NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (notice_id, agency)
);

CREATE TABLE surveillance_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    enabled BOOLEAN NOT NULL,
    wash_window_seconds INT NOT NULL,
    cancel_window_seconds INT NOT NULL,
    cancel_min_count INT NOT NULL,
    cancel_ratio_bps INT NOT NULL CHECK (cancel_ratio_bps BETWEEN 1 AND 10000),
    cancel_move_bps INT NOT NULL,
    push_window_seconds INT NOT NULL,
    push_min_prints INT NOT NULL,
    push_max_print_quote NUMERIC(39, 0) NOT NULL,
    push_band_bps INT NOT NULL,
    risky_window_seconds INT NOT NULL,
    shared_window_seconds INT NOT NULL,
    shared_min_accounts INT NOT NULL CHECK (shared_min_accounts >= 2),
    pass_window_seconds INT NOT NULL,
    pass_near_bps INT NOT NULL CHECK (pass_near_bps BETWEEN 1 AND 10000),
    scan_interval_seconds INT NOT NULL CHECK (scan_interval_seconds > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);

CREATE TABLE surveillance_alerts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    rule TEXT NOT NULL CHECK (rule IN (
        'wash', 'cancel_burst', 'price_push',
        'risky_withdraw', 'shared_device', 'pass_through'
    )),
    subject_key BYTEA NOT NULL,
    window_start TIMESTAMPTZ NOT NULL,
    detail JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, rule, subject_key, window_start)
);

CREATE TABLE surveillance_dispositions (
    id BIGSERIAL PRIMARY KEY,
    alert_id UUID NOT NULL REFERENCES surveillance_alerts (id),
    outcome TEXT NOT NULL CHECK (outcome IN ('not_suspicious', 'watch', 'report')),
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    note TEXT NOT NULL CHECK (char_length(note) <= 200),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE complaints (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    code TEXT NOT NULL,
    subject TEXT NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 120),
    body TEXT NOT NULL CHECK (char_length(body) BETWEEN 1 AND 4000),
    opened_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, code)
);

CREATE TABLE complaint_events (
    id BIGSERIAL PRIMARY KEY,
    complaint_id UUID NOT NULL REFERENCES complaints (id),
    kind TEXT NOT NULL CHECK (kind IN ('assigned', 'resolved')),
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    outcome TEXT CHECK (outcome IN ('upheld', 'rejected')),
    result TEXT,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (kind <> 'resolved' OR (outcome IS NOT NULL AND char_length(result) BETWEEN 1 AND 2000))
);

CREATE TABLE procedure_versions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    code TEXT NOT NULL CHECK (code IN (
        'risk', 'issuance', 'custody', 'trading', 'house',
        'aml', 'disclosure', 'control', 'surveillance', 'complaints'
    )),
    body_sha256 BYTEA NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('in_dossier', 'issued')),
    mof_opinion_ref TEXT,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (status <> 'issued' OR (mof_opinion_ref IS NOT NULL AND char_length(mof_opinion_ref) >= 4))
);

CREATE TABLE incidents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT REFERENCES markets (id),
    level TEXT NOT NULL CHECK (level IN ('S1', 'S2', 'S3', 'S4')),
    customer_impact BOOLEAN NOT NULL,
    reason TEXT NOT NULL,
    opened_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id)
);

ALTER TABLE venue_controls
    ADD CONSTRAINT venue_controls_halt_incident
    FOREIGN KEY (halt_incident_id) REFERENCES incidents (id);

CREATE TABLE incident_events (
    id BIGSERIAL PRIMARY KEY,
    incident_id UUID NOT NULL REFERENCES incidents (id),
    kind TEXT NOT NULL CHECK (kind IN ('note', 'below_threshold', 'reopened')),
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    note TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE disclosures (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL CHECK (kind IN (
        'listing', 'incident', 'knowledge', 'financial', 'abnormal'
    )),
    title TEXT,
    body TEXT,
    body_sha256 BYTEA,
    listing_notice_id UUID REFERENCES listing_notices (id),
    incident_id UUID REFERENCES incidents (id),
    period TEXT,
    signed_at TIMESTAMPTZ,
    published_at TIMESTAMPTZ,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (
        kind IN ('knowledge', 'financial')
        OR published_at IS NULL
        OR (actor_b IS NOT NULL AND actor_a <> actor_b)
    )
);

CREATE TABLE fee_proposals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT REFERENCES markets (id),
    maker_fee_bps INT NOT NULL CHECK (maker_fee_bps BETWEEN 0 AND 10000),
    taker_fee_bps INT NOT NULL CHECK (taker_fee_bps BETWEEN 0 AND 10000),
    vat_bps INT NOT NULL CHECK (vat_bps BETWEEN 0 AND 10000),
    announced_at TIMESTAMPTZ NOT NULL,
    effective_at TIMESTAMPTZ NOT NULL,
    proposer_id UUID NOT NULL REFERENCES staff_members (id),
    approver_id UUID REFERENCES staff_members (id),
    fee_schedule_id UUID REFERENCES fee_schedules (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (approver_id IS NULL OR proposer_id <> approver_id)
);

CREATE TABLE sweep_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL CHECK (kind IN ('fee', 'tax')),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    reference TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL CHECK (status IN ('awaiting_bank', 'posted')),
    tx_id UUID,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE regulatory_reports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    month DATE NOT NULL,
    version INT NOT NULL,
    content_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, month, version)
);

CREATE TABLE complaint_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    deadline_days INT NOT NULL CHECK (deadline_days BETWEEN 1 AND 90),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);

INSERT INTO venue_controls (venue_id, trading_halted, issuance_enabled, house_enabled)
SELECT id, FALSE, FALSE, FALSE FROM venues
ON CONFLICT (venue_id) DO NOTHING;

INSERT INTO complaint_parameters (venue_id, deadline_days, effective_at)
SELECT id, 15, TIMESTAMPTZ '2000-01-01 00:00:00+00' FROM venues
ON CONFLICT DO NOTHING;

INSERT INTO surveillance_parameters (
    venue_id, enabled,
    wash_window_seconds, cancel_window_seconds, cancel_min_count, cancel_ratio_bps, cancel_move_bps,
    push_window_seconds, push_min_prints, push_max_print_quote, push_band_bps,
    risky_window_seconds, shared_window_seconds, shared_min_accounts,
    pass_window_seconds, pass_near_bps, scan_interval_seconds, effective_at
)
SELECT id,
       id = 'vn',
       300, 120, 5, 8000, 50,
       300, 5, 1000000, 100,
       3600, 86400, 3,
       86400, 8000, 60,
       TIMESTAMPTZ '2000-01-01 00:00:00+00'
FROM venues
ON CONFLICT DO NOTHING;

ALTER TABLE ledger_entries DROP CONSTRAINT IF EXISTS ledger_entries_account_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_account_check CHECK (
    (account IN ('client_available', 'client_locked', 'withdrawal_broadcast', 'shortfall')
        AND owner_account_id IS NOT NULL)
    OR account = 'suspense'
    OR (account IN (
        'client_custody', 'operating_float', 'network_fee', 'bank_client', 'bank_fee_tax',
        'fee', 'tax', 'opening'
    ) AND owner_account_id IS NULL)
);
ALTER TABLE ledger_entries DROP CONSTRAINT IF EXISTS ledger_entries_token_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_token_check CHECK (
    (account NOT IN ('client_custody', 'withdrawal_broadcast', 'network_fee') OR token_ticker <> 'VND')
    AND (account NOT IN ('bank_client', 'bank_fee_tax') OR token_ticker = 'VND')
);

-- ============================================================================
-- Triggers
-- ============================================================================

CREATE OR REPLACE FUNCTION staff_signing_not_customer()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.signing_address IS NOT NULL THEN
        NEW.signing_address := lower(NEW.signing_address);
        IF EXISTS (
            SELECT 1 FROM accounts
            WHERE venue_id = NEW.venue_id AND lower(signing_address) = NEW.signing_address
        ) THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER staff_signing_not_customer
BEFORE INSERT OR UPDATE OF signing_address ON staff_members
FOR EACH ROW
EXECUTE PROCEDURE staff_signing_not_customer();

CREATE OR REPLACE FUNCTION accounts_signing_not_staff()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM staff_members
        WHERE venue_id = NEW.venue_id
          AND signing_address IS NOT NULL
          AND signing_address = lower(NEW.signing_address)
    ) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER accounts_signing_not_staff
BEFORE INSERT OR UPDATE OF signing_address ON accounts
FOR EACH ROW
EXECUTE PROCEDURE accounts_signing_not_staff();

CREATE OR REPLACE FUNCTION accounts_close_only_guard()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.status <> 'restricted' THEN
        NEW.close_only := FALSE;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER accounts_close_only_guard
BEFORE UPDATE OF status, close_only ON accounts
FOR EACH ROW
EXECUTE PROCEDURE accounts_close_only_guard();

CREATE OR REPLACE FUNCTION audit_log_no_pii()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    scrubbed TEXT;
BEGIN
    IF NEW.actor_staff_id IS NOT NULL THEN
        scrubbed := regexp_replace(
            NEW.detail::text,
            '[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}',
            '',
            'g'
        );
        IF scrubbed ~ '[0-9]{9}' THEN
            RAISE EXCEPTION 'PII_IN_AUDIT';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER audit_log_no_pii
BEFORE INSERT ON audit_log
FOR EACH ROW
EXECUTE PROCEDURE audit_log_no_pii();

-- ============================================================================
-- Staff helpers
-- ============================================================================

CREATE OR REPLACE FUNCTION staff_has_role(p_staff UUID, p_role staff_role)
RETURNS BOOLEAN
LANGUAGE sql
STABLE
AS $$
    SELECT EXISTS (
        SELECT 1
        FROM (
            SELECT DISTINCT ON (role) role, action
            FROM staff_role_events
            WHERE staff_id = p_staff
            ORDER BY role, id DESC
        ) latest
        WHERE latest.role = p_role AND latest.action = 'grant'
    );
$$;

-- The two bootstrap staff may approve immediately. Everyone else waits 86400 seconds.
CREATE OR REPLACE FUNCTION staff_may_approve(p_staff UUID)
RETURNS BOOLEAN
LANGUAGE sql
STABLE
AS $$
    SELECT EXISTS (
        SELECT 1
        FROM staff_members s
        WHERE s.id = p_staff
          AND NOT s.is_system
          AND s.disabled_at IS NULL
          AND (
              s.created_at <= CURRENT_TIMESTAMP - INTERVAL '86400 seconds'
              OR s.id IN (
                  SELECT id FROM staff_members
                  WHERE venue_id = s.venue_id AND NOT is_system
                  ORDER BY created_at, id
                  LIMIT 2
              )
          )
    );
$$;

CREATE OR REPLACE FUNCTION assert_staff(
    p_staff UUID,
    p_venue TEXT,
    p_role staff_role,
    p_subject UUID
) RETURNS VOID
LANGUAGE plpgsql
AS $$
DECLARE
    v_staff staff_members%ROWTYPE;
BEGIN
    SELECT * INTO v_staff FROM staff_members WHERE id = p_staff;
    IF NOT FOUND OR v_staff.venue_id <> p_venue OR v_staff.is_system OR v_staff.disabled_at IS NOT NULL THEN
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    IF NOT staff_may_approve(p_staff) THEN
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    IF NOT staff_has_role(p_staff, p_role) THEN
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    IF p_subject IS NOT NULL AND v_staff.subject_account_id IS NOT NULL
       AND v_staff.subject_account_id = p_subject THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
END;
$$;

CREATE OR REPLACE FUNCTION audit_staff(p_staff UUID, p_action TEXT, p_detail JSONB)
RETURNS VOID
LANGUAGE plpgsql
AS $$
BEGIN
    INSERT INTO audit_log (actor_account_id, actor_staff_id, action, detail)
    VALUES (NULL, p_staff, p_action, COALESCE(p_detail, '{}'::jsonb));
END;
$$;

CREATE OR REPLACE FUNCTION staff_bootstrap(
    p_venue TEXT,
    p_name_a TEXT,
    p_addr_a TEXT,
    p_roles_a TEXT[],
    p_name_b TEXT,
    p_addr_b TEXT,
    p_roles_b TEXT[]
) RETURNS TABLE (staff_a UUID, staff_b UUID)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_a UUID;
    v_b UUID;
    v_role TEXT;
BEGIN
    IF EXISTS (
        SELECT 1 FROM staff_members WHERE venue_id = p_venue AND NOT is_system
    ) THEN
        RAISE EXCEPTION 'STAFF_BOOTSTRAPPED';
    END IF;
    IF p_addr_a IS NULL OR p_addr_b IS NULL OR lower(p_addr_a) = lower(p_addr_b) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO staff_members (venue_id, display_name, signing_address)
    VALUES (p_venue, p_name_a, lower(p_addr_a))
    RETURNING id INTO v_a;
    INSERT INTO staff_members (venue_id, display_name, signing_address)
    VALUES (p_venue, p_name_b, lower(p_addr_b))
    RETURNING id INTO v_b;
    FOREACH v_role IN ARRAY COALESCE(p_roles_a, ARRAY[]::TEXT[]) LOOP
        INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b)
        VALUES (v_a, v_role::staff_role, 'grant', v_a, v_b);
    END LOOP;
    FOREACH v_role IN ARRAY COALESCE(p_roles_b, ARRAY[]::TEXT[]) LOOP
        INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b)
        VALUES (v_b, v_role::staff_role, 'grant', v_a, v_b);
    END LOOP;
    staff_a := v_a;
    staff_b := v_b;
    RETURN NEXT;
END;
$$;

CREATE OR REPLACE FUNCTION staff_create(
    p_venue TEXT,
    p_name TEXT,
    p_addr TEXT,
    p_actor UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
BEGIN
    PERFORM assert_staff(p_actor, p_venue, 'legal', NULL);
    INSERT INTO staff_members (venue_id, display_name, signing_address)
    VALUES (p_venue, p_name, lower(p_addr))
    RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor, 'staff_create', jsonb_build_object('staff_id', v_id));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION staff_grant_role(
    p_staff UUID,
    p_role staff_role,
    p_action TEXT,
    p_actor_a UUID,
    p_actor_b UUID
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
BEGIN
    IF p_action NOT IN ('grant', 'revoke') OR p_actor_a = p_actor_b
       OR p_staff = p_actor_a OR p_staff = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    SELECT venue_id INTO v_venue FROM staff_members WHERE id = p_staff;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor_a, v_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, v_venue, 'legal', NULL);
    INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b)
    VALUES (p_staff, p_role, p_action, p_actor_a, p_actor_b);
    PERFORM audit_staff(p_actor_a, 'staff_role', jsonb_build_object(
        'staff_id', p_staff, 'role', p_role::text, 'action', p_action, 'actor_b', p_actor_b
    ));
END;
$$;

CREATE OR REPLACE FUNCTION staff_set_subject(
    p_staff UUID,
    p_account UUID,
    p_actor_a UUID,
    p_actor_b UUID
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    SELECT venue_id INTO v_venue FROM staff_members WHERE id = p_staff;
    PERFORM assert_staff(p_actor_a, v_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, v_venue, 'legal', NULL);
    UPDATE staff_members SET subject_account_id = p_account WHERE id = p_staff;
END;
$$;

-- ============================================================================
-- Account status. One-actor keeps phase B rules, plus the second-person door.
-- ============================================================================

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
BEGIN
    PERFORM apply_account_status_pair(p_account_id, p_new_status, p_actor_staff_id, NULL, p_reason);
END;
$$;

CREATE OR REPLACE FUNCTION apply_account_status_pair(
    p_account_id UUID,
    p_new_status account_status,
    p_actor_a UUID,
    p_actor_b UUID,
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
    v_prev_reason TEXT;
    v_edd BOOLEAN;
BEGIN
    v_edd := p_actor_b IS NOT NULL;
    IF p_reason IS NOT NULL AND length(p_reason) > 200 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_reason IS NOT NULL AND p_reason ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_edd AND p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;

    SELECT * INTO v_account FROM accounts WHERE id = p_account_id FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    SELECT * INTO v_staff FROM staff_members WHERE id = p_actor_a;
    IF NOT FOUND OR v_staff.venue_id <> v_account.venue_id THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_staff.subject_account_id IS NOT NULL AND v_staff.subject_account_id = p_account_id THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    IF v_edd THEN
        PERFORM assert_staff(p_actor_a, v_account.venue_id, 'kyc', p_account_id);
        PERFORM assert_staff(p_actor_b, v_account.venue_id, 'kyc', p_account_id);
    END IF;

    IF p_new_status = 'approved' THEN
        IF v_account.status NOT IN ('in_review', 'restricted', 'suspended') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;

        IF v_account.status IN ('restricted', 'suspended') THEN
            SELECT reason INTO v_prev_reason
            FROM account_status_events
            WHERE account_id = p_account_id
            ORDER BY id DESC
            LIMIT 1;
            IF v_prev_reason IN ('deposit_reorg_shortfall', 'surveillance_sanctions') THEN
                IF NOT v_edd THEN
                    RAISE EXCEPTION 'APPROVAL_NEEDS_SECOND';
                END IF;
                SELECT s.* INTO v_screening
                FROM screening_results s
                JOIN kyc_applications a ON a.id = s.application_id
                WHERE a.account_id = p_account_id
                ORDER BY s.at DESC
                LIMIT 1;
                IF NOT FOUND OR v_screening.outcome = 'hit_sanctions' THEN
                    IF FOUND AND v_screening.outcome = 'hit_sanctions' THEN
                        RAISE EXCEPTION 'SCREENING_BLOCKED';
                    END IF;
                    RAISE EXCEPTION 'SCREENING_REQUIRED';
                END IF;
                IF v_screening.outcome <> 'clear' THEN
                    RAISE EXCEPTION 'SCREENING_REQUIRED';
                END IF;
            END IF;
            UPDATE accounts SET status = 'approved', close_only = FALSE WHERE id = p_account_id;
            INSERT INTO account_status_events (account_id, status, actor_staff_id, actor_staff_id_b, reason)
            VALUES (p_account_id, 'approved', p_actor_a, p_actor_b, p_reason);
            INSERT INTO audit_log (actor_account_id, actor_staff_id, action, detail)
            VALUES (
                NULL, p_actor_a, 'account_approved',
                jsonb_build_object('account_id', p_account_id, 'staff_id', p_actor_a, 'restored', true)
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
        IF NOT FOUND THEN
            RAISE EXCEPTION 'SCREENING_REQUIRED';
        END IF;
        IF v_screening.outcome = 'hit_sanctions' THEN
            RAISE EXCEPTION 'SCREENING_BLOCKED';
        END IF;
        IF v_screening.outcome IN ('hit_pep', 'inconclusive') AND NOT v_edd THEN
            RAISE EXCEPTION 'APPROVAL_NEEDS_SECOND';
        END IF;
        IF v_screening.outcome NOT IN ('clear', 'hit_pep', 'inconclusive') THEN
            RAISE EXCEPTION 'SCREENING_REQUIRED';
        END IF;
        IF v_screening.outcome <> 'clear' AND NOT v_edd THEN
            RAISE EXCEPTION 'APPROVAL_NEEDS_SECOND';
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
            investor_class = v_investor,
            close_only = FALSE
        WHERE id = p_account_id;

        UPDATE kyc_applications
        SET decision = 'approved',
            decided_by = p_actor_a,
            decided_at = CURRENT_TIMESTAMP,
            decision_reason = p_reason
        WHERE id = v_app.id;

        INSERT INTO account_status_events (account_id, status, actor_staff_id, actor_staff_id_b, reason)
        VALUES (p_account_id, 'approved', p_actor_a, p_actor_b, p_reason);

        INSERT INTO audit_log (actor_account_id, actor_staff_id, action, detail)
        VALUES (
            NULL, p_actor_a, 'account_approved',
            jsonb_build_object('account_id', p_account_id, 'staff_id', p_actor_a, 'party_kind', v_kind::text)
        );
        RETURN;
    END IF;

    IF p_new_status = 'draft' THEN
        IF v_account.status <> 'in_review' THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        UPDATE kyc_applications
        SET decision = 'rejected',
            decided_by = p_actor_a,
            decided_at = CURRENT_TIMESTAMP,
            decision_reason = p_reason
        WHERE id = (
            SELECT id FROM kyc_applications
            WHERE account_id = p_account_id AND decision IS NULL
            ORDER BY submitted_at DESC
            LIMIT 1
        );
        UPDATE accounts SET status = 'draft' WHERE id = p_account_id;
        INSERT INTO account_status_events (account_id, status, actor_staff_id, actor_staff_id_b, reason)
        VALUES (p_account_id, 'draft', p_actor_a, p_actor_b, p_reason);
        RETURN;
    END IF;

    IF p_new_status IN ('restricted', 'suspended') THEN
        IF v_account.status NOT IN ('approved', 'restricted', 'suspended') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        UPDATE accounts SET status = p_new_status WHERE id = p_account_id;
        INSERT INTO account_status_events (account_id, status, actor_staff_id, actor_staff_id_b, reason)
        VALUES (p_account_id, p_new_status, p_actor_a, p_actor_b, p_reason);
        RETURN;
    END IF;

    IF p_new_status = 'closed' THEN
        IF v_account.status NOT IN ('approved', 'restricted', 'suspended') THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        UPDATE accounts SET status = 'closed' WHERE id = p_account_id;
        INSERT INTO account_status_events (account_id, status, actor_staff_id, actor_staff_id_b, reason)
        VALUES (p_account_id, 'closed', p_actor_a, p_actor_b, p_reason);
        RETURN;
    END IF;

    RAISE EXCEPTION 'INVALID_PARAMETER';
END;
$$;

CREATE OR REPLACE FUNCTION apply_account_status_edd(
    p_account_id UUID,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    PERFORM apply_account_status_pair(p_account_id, 'approved', p_actor_a, p_actor_b, p_reason);
END;
$$;

CREATE OR REPLACE FUNCTION set_close_only(p_account_id UUID, p_actor UUID, p_enabled BOOLEAN)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_account accounts%ROWTYPE;
BEGIN
    SELECT * INTO v_account FROM accounts WHERE id = p_account_id FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor, v_account.venue_id, 'compliance', p_account_id);
    IF p_enabled AND v_account.status <> 'restricted' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    UPDATE accounts SET close_only = p_enabled AND status = 'restricted' WHERE id = p_account_id;
    PERFORM audit_staff(p_actor, 'close_only', jsonb_build_object(
        'account_id', p_account_id, 'enabled', p_enabled
    ));
END;
$$;

-- ============================================================================
-- Fees
-- ============================================================================

CREATE OR REPLACE FUNCTION fee_schedule_insert(
    p_venue TEXT,
    p_market TEXT,
    p_maker INT,
    p_taker INT,
    p_vat INT,
    p_announced TIMESTAMPTZ,
    p_effective TIMESTAMPTZ,
    p_opening BOOLEAN,
    p_actor UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
BEGIN
    INSERT INTO fee_schedules (
        venue_id, market_id, maker_fee_bps, taker_fee_bps, vat_bps,
        announced_at, effective_at, opening, created_by
    ) VALUES (
        p_venue, p_market, p_maker, p_taker, p_vat,
        p_announced, p_effective, p_opening, p_actor
    ) RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION fee_schedule_propose(
    p_venue TEXT,
    p_market TEXT,
    p_maker INT,
    p_taker INT,
    p_vat INT,
    p_announced TIMESTAMPTZ,
    p_effective TIMESTAMPTZ,
    p_actor UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
BEGIN
    PERFORM assert_staff(p_actor, p_venue, 'market', NULL);
    IF p_effective < p_announced + INTERVAL '30 days' THEN
        RAISE EXCEPTION 'FEE_WINDOW';
    END IF;
    INSERT INTO fee_proposals (
        venue_id, market_id, maker_fee_bps, taker_fee_bps, vat_bps,
        announced_at, effective_at, proposer_id
    ) VALUES (
        p_venue, p_market, p_maker, p_taker, p_vat, p_announced, p_effective, p_actor
    ) RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION fee_schedule_approve(p_proposal UUID, p_actor UUID)
RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_row fee_proposals%ROWTYPE;
    v_id UUID;
BEGIN
    SELECT * INTO v_row FROM fee_proposals WHERE id = p_proposal FOR UPDATE;
    IF NOT FOUND OR v_row.fee_schedule_id IS NOT NULL THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF v_row.proposer_id = p_actor THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM assert_staff(p_actor, v_row.venue_id, 'market', NULL);
    IF v_row.effective_at < v_row.announced_at + INTERVAL '30 days' THEN
        RAISE EXCEPTION 'FEE_WINDOW';
    END IF;
    INSERT INTO fee_schedules (
        venue_id, market_id, maker_fee_bps, taker_fee_bps, vat_bps,
        announced_at, effective_at, opening, created_by
    ) VALUES (
        v_row.venue_id, v_row.market_id, v_row.maker_fee_bps, v_row.taker_fee_bps, v_row.vat_bps,
        v_row.announced_at, v_row.effective_at, FALSE, v_row.proposer_id
    ) RETURNING id INTO v_id;
    UPDATE fee_proposals SET approver_id = p_actor, fee_schedule_id = v_id WHERE id = p_proposal;
    PERFORM audit_staff(p_actor, 'fee_schedule_approve', jsonb_build_object(
        'proposal_id', p_proposal, 'fee_schedule_id', v_id
    ));
    RETURN v_id;
END;
$$;

-- ============================================================================
-- Withdrawal halt, two people. The one-actor function stays for the superuser.
-- ============================================================================

CREATE OR REPLACE FUNCTION halt_clear(
    p_venue_id TEXT,
    p_token TEXT,
    p_actor_a UUID,
    p_actor_b UUID
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_controls asset_controls%ROWTYPE;
    v_recon reconciliations%ROWTYPE;
    v_halted_at TIMESTAMPTZ;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue_id, 'reconciliation', NULL);
    PERFORM assert_staff(p_actor_b, p_venue_id, 'reconciliation', NULL);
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
    VALUES (p_venue_id, p_token, TRUE, TRUE, 'halt_clear', p_actor_a);
    PERFORM audit_staff(p_actor_a, 'halt_clear', jsonb_build_object('token', p_token, 'actor_b', p_actor_b));
END;
$$;

-- ============================================================================
-- Markets, book halt, circuit breaker
-- ============================================================================

CREATE OR REPLACE FUNCTION disclosure_ready(p_incident UUID)
RETURNS BOOLEAN
LANGUAGE plpgsql
STABLE
AS $$
DECLARE
    v_row incidents%ROWTYPE;
    v_due TIMESTAMPTZ;
BEGIN
    IF p_incident IS NULL THEN
        RETURN TRUE;
    END IF;
    SELECT * INTO v_row FROM incidents WHERE id = p_incident;
    IF NOT FOUND THEN
        RETURN TRUE;
    END IF;
    IF v_row.level NOT IN ('S1', 'S2') OR NOT v_row.customer_impact THEN
        RETURN TRUE;
    END IF;
    v_due := v_row.opened_at + INTERVAL '24 hours';
    IF EXISTS (
        SELECT 1 FROM disclosures
        WHERE incident_id = p_incident AND kind = 'incident'
          AND published_at IS NOT NULL AND published_at <= v_due
    ) THEN
        RETURN TRUE;
    END IF;
    IF EXISTS (
        SELECT 1 FROM incident_events e
        JOIN staff_members s ON s.id = e.actor_staff_id
        WHERE e.incident_id = p_incident
          AND e.kind = 'below_threshold'
          AND char_length(e.note) > 0
          AND e.at <= v_due
          AND staff_has_role(e.actor_staff_id, 'legal')
    ) THEN
        RETURN TRUE;
    END IF;
    RETURN FALSE;
END;
$$;

CREATE OR REPLACE FUNCTION assert_market_disclosure(p_market TEXT)
RETURNS VOID
LANGUAGE plpgsql
AS $$
DECLARE
    v_id UUID;
BEGIN
    FOR v_id IN
        SELECT id FROM incidents
        WHERE market_id = p_market
          AND level IN ('S1', 'S2')
          AND customer_impact
    LOOP
        IF NOT disclosure_ready(v_id) THEN
            RAISE EXCEPTION 'DISCLOSURE_LATE';
        END IF;
    END LOOP;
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

CREATE OR REPLACE FUNCTION circuit_check(p_market TEXT)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_band INT;
    v_window INT;
    v_first NUMERIC;
    v_last NUMERIC;
    v_count INT;
    v_move INT;
    v_venue TEXT;
BEGIN
    SELECT band_bps, window_seconds INTO v_band, v_window
    FROM circuit_breakers
    WHERE market_id = p_market AND effective_at <= CURRENT_TIMESTAMP
    ORDER BY effective_at DESC
    LIMIT 1;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    SELECT COUNT(*),
           (ARRAY_AGG(price ORDER BY timestamp ASC, id ASC))[1],
           (ARRAY_AGG(price ORDER BY timestamp DESC, id DESC))[1]
    INTO v_count, v_first, v_last
    FROM trades
    WHERE market_id = p_market
      AND timestamp >= CURRENT_TIMESTAMP - make_interval(secs => v_window);
    IF v_count < 2 OR v_first IS NULL OR v_first = 0 THEN
        RETURN;
    END IF;
    v_move := trunc(abs(v_last - v_first) * 10000 / v_first)::int;
    IF v_move >= v_band THEN
        SELECT venue_id INTO v_venue FROM markets WHERE id = p_market;
        PERFORM apply_market_status(
            p_market, 'halt', system_staff_id(v_venue), NULL, 'circuit_breaker'
        );
    END IF;
END;
$$;

CREATE OR REPLACE FUNCTION book_halt(
    p_venue TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_customer_impact BOOLEAN,
    p_reason TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_incident UUID;
    v_market RECORD;
    v_controls RECORD;
BEGIN
    IF p_customer_impact IS NULL OR p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_reason IS NULL OR length(p_reason) = 0 OR length(p_reason) > 200 OR p_reason ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
    INSERT INTO incidents (venue_id, level, customer_impact, reason, actor_a, actor_b)
    VALUES (p_venue, 'S1', p_customer_impact, p_reason, p_actor_a, p_actor_b)
    RETURNING id INTO v_incident;
    UPDATE venue_controls
    SET trading_halted = TRUE, halt_incident_id = v_incident
    WHERE venue_id = p_venue;
    FOR v_market IN
        SELECT id, status FROM markets
        WHERE venue_id = p_venue AND status IN ('trading', 'post_only')
        FOR UPDATE
    LOOP
        UPDATE markets SET status = 'halt' WHERE id = v_market.id;
        INSERT INTO market_status_events (market_id, status, reason, actor_a, actor_b)
        VALUES (v_market.id, 'halt', p_reason, p_actor_a, p_actor_b);
    END LOOP;
    FOR v_controls IN
        SELECT token_ticker, credits_enabled FROM asset_controls
        WHERE venue_id = p_venue
        FOR UPDATE
    LOOP
        UPDATE asset_controls SET withdrawals_enabled = FALSE
        WHERE venue_id = p_venue AND token_ticker = v_controls.token_ticker;
        INSERT INTO halt_events (
            venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id
        ) VALUES (
            p_venue, v_controls.token_ticker, FALSE, v_controls.credits_enabled, 'book_halt', p_actor_a
        );
    END LOOP;
    RETURN v_incident;
END;
$$;

CREATE OR REPLACE FUNCTION book_resume(
    p_venue TEXT,
    p_actor_market UUID,
    p_actor_recon UUID
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_controls venue_controls%ROWTYPE;
    v_opened TIMESTAMPTZ;
    v_token TEXT;
    v_recon reconciliations%ROWTYPE;
BEGIN
    IF p_actor_market = p_actor_recon THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM assert_staff(p_actor_market, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_recon, p_venue, 'reconciliation', NULL);
    SELECT * INTO v_controls FROM venue_controls WHERE venue_id = p_venue FOR UPDATE;
    IF NOT FOUND OR NOT v_controls.trading_halted THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF NOT disclosure_ready(v_controls.halt_incident_id) THEN
        RAISE EXCEPTION 'DISCLOSURE_LATE';
    END IF;
    SELECT opened_at INTO v_opened FROM incidents WHERE id = v_controls.halt_incident_id;
    FOR v_token IN
        SELECT DISTINCT token_ticker FROM asset_policies WHERE venue_id = p_venue
    LOOP
        SELECT * INTO v_recon
        FROM reconciliations
        WHERE venue_id = p_venue AND token_ticker = v_token
        ORDER BY id DESC
        LIMIT 1;
        IF NOT FOUND OR NOT v_recon.clean OR v_recon.at <= v_opened THEN
            RAISE EXCEPTION 'RECON_HALT';
        END IF;
    END LOOP;
    UPDATE venue_controls
    SET trading_halted = FALSE
    WHERE venue_id = p_venue;
END;
$$;

CREATE OR REPLACE FUNCTION set_issuance_enabled(p_venue TEXT, p_enabled BOOLEAN, p_actor UUID)
RETURNS VOID
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'ISSUANCE_DISABLED';
END;
$$;

CREATE OR REPLACE FUNCTION set_house_enabled(p_venue TEXT, p_enabled BOOLEAN, p_actor UUID)
RETURNS VOID
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'HOUSE_DISABLED';
END;
$$;

-- ============================================================================
-- Complaints, procedures, disclosures, incidents
-- ============================================================================

CREATE OR REPLACE FUNCTION complaint_assign(p_complaint UUID, p_actor UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_row complaints%ROWTYPE;
    v_name TEXT;
BEGIN
    SELECT * INTO v_row FROM complaints WHERE id = p_complaint FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'COMPLAINT_NOT_FOUND';
    END IF;
    PERFORM assert_staff(p_actor, v_row.venue_id, 'support', v_row.account_id);
    SELECT display_name INTO v_name FROM staff_members WHERE id = p_actor;
    IF v_name IS NOT NULL AND (position(v_name in v_row.subject) > 0 OR position(v_name in v_row.body) > 0) THEN
        RAISE EXCEPTION 'COMPLAINT_CONFLICT';
    END IF;
    INSERT INTO complaint_events (complaint_id, kind, actor_staff_id)
    VALUES (p_complaint, 'assigned', p_actor);
END;
$$;

CREATE OR REPLACE FUNCTION complaint_resolve(
    p_complaint UUID,
    p_actor UUID,
    p_outcome TEXT,
    p_result TEXT
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_row complaints%ROWTYPE;
    v_name TEXT;
BEGIN
    IF p_outcome NOT IN ('upheld', 'rejected')
       OR p_result IS NULL OR char_length(p_result) < 1 OR char_length(p_result) > 2000 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT * INTO v_row FROM complaints WHERE id = p_complaint FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'COMPLAINT_NOT_FOUND';
    END IF;
    PERFORM assert_staff(p_actor, v_row.venue_id, 'support', v_row.account_id);
    SELECT display_name INTO v_name FROM staff_members WHERE id = p_actor;
    IF v_name IS NOT NULL AND (position(v_name in v_row.subject) > 0 OR position(v_name in v_row.body) > 0) THEN
        RAISE EXCEPTION 'COMPLAINT_CONFLICT';
    END IF;
    INSERT INTO complaint_events (complaint_id, kind, actor_staff_id, outcome, result)
    VALUES (p_complaint, 'resolved', p_actor, p_outcome, p_result);
END;
$$;

CREATE OR REPLACE FUNCTION procedure_insert(
    p_venue TEXT,
    p_code TEXT,
    p_hash BYTEA,
    p_status TEXT,
    p_mof TEXT,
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
    IF p_status = 'issued' AND char_length(COALESCE(NULLIF(p_mof, ''), '')) < 4 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'legal', NULL);
    INSERT INTO procedure_versions (venue_id, code, body_sha256, status, mof_opinion_ref, actor_a, actor_b)
    VALUES (p_venue, p_code, p_hash, p_status, NULLIF(p_mof, ''), p_actor_a, p_actor_b)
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
    INSERT INTO disclosures (
        venue_id, kind, title, body, body_sha256, listing_notice_id, incident_id,
        period, signed_at, published_at, actor_a, actor_b
    ) VALUES (
        p_venue, p_kind, p_title, p_body, p_hash, p_listing, p_incident,
        p_period, p_signed, CURRENT_TIMESTAMP, p_actor_a, p_actor_b
    ) RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION incident_open(
    p_venue TEXT,
    p_market TEXT,
    p_level TEXT,
    p_customer_impact BOOLEAN,
    p_reason TEXT,
    p_actor UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
BEGIN
    IF p_level NOT IN ('S1', 'S2', 'S3', 'S4') OR p_customer_impact IS NULL THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_reason IS NULL OR length(p_reason) = 0 OR length(p_reason) > 200 OR p_reason ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor, p_venue, 'market', NULL);
    INSERT INTO incidents (venue_id, market_id, level, customer_impact, reason, actor_a)
    VALUES (p_venue, p_market, p_level, p_customer_impact, p_reason, p_actor)
    RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION incident_note(
    p_incident UUID,
    p_kind TEXT,
    p_note TEXT,
    p_actor UUID
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
BEGIN
    IF p_kind NOT IN ('note', 'below_threshold', 'reopened')
       OR p_note IS NULL OR char_length(p_note) < 1 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT venue_id INTO v_venue FROM incidents WHERE id = p_incident;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF p_kind = 'below_threshold' THEN
        PERFORM assert_staff(p_actor, v_venue, 'legal', NULL);
    ELSE
        PERFORM assert_staff(p_actor, v_venue, 'market', NULL);
    END IF;
    INSERT INTO incident_events (incident_id, kind, actor_staff_id, note)
    VALUES (p_incident, p_kind, p_actor, p_note);
END;
$$;

CREATE OR REPLACE FUNCTION surveillance_dispose(
    p_alert UUID,
    p_outcome TEXT,
    p_note TEXT,
    p_actor UUID
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_venue TEXT;
BEGIN
    IF p_outcome NOT IN ('not_suspicious', 'watch', 'report')
       OR p_note IS NULL OR char_length(p_note) < 1 OR char_length(p_note) > 200
       OR p_note ~ '[0-9]{9}' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT venue_id INTO v_venue FROM surveillance_alerts WHERE id = p_alert;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor, v_venue, 'compliance', NULL);
    INSERT INTO surveillance_dispositions (alert_id, outcome, actor_staff_id, note)
    VALUES (p_alert, p_outcome, p_actor, p_note);
END;
$$;

CREATE OR REPLACE FUNCTION sweep_request(
    p_venue TEXT,
    p_kind TEXT,
    p_amount NUMERIC,
    p_actor_a UUID,
    p_actor_b UUID
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_unswept NUMERIC;
BEGIN
    IF p_kind NOT IN ('fee', 'tax') OR p_amount IS NULL OR p_amount <= 0 OR p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM assert_staff(p_actor_a, p_venue, 'reconciliation', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    PERFORM pg_advisory_xact_lock(hashtext(p_venue || ':sweep'));
    IF p_kind = 'fee' THEN
        SELECT COALESCE(SUM(credit - debit), 0) INTO v_unswept
        FROM ledger_entries
        WHERE venue_id = p_venue AND account = 'fee' AND token_ticker = 'VND';
        v_unswept := v_unswept - COALESCE((
            SELECT SUM(debit) FROM ledger_entries
            WHERE venue_id = p_venue AND account = 'bank_fee_tax'
              AND token_ticker = 'VND' AND business_code = 'fee_sweep'
        ), 0);
    ELSE
        SELECT COALESCE(SUM(credit - debit), 0) INTO v_unswept
        FROM ledger_entries
        WHERE venue_id = p_venue AND account = 'tax' AND token_ticker = 'VND';
        v_unswept := v_unswept - COALESCE((
            SELECT SUM(debit) FROM ledger_entries
            WHERE venue_id = p_venue AND account = 'bank_fee_tax'
              AND token_ticker = 'VND' AND business_code = 'tax_sweep'
        ), 0);
    END IF;
    IF p_amount > v_unswept THEN
        RAISE EXCEPTION 'SWEEP_EXCEEDS';
    END IF;
    INSERT INTO sweep_requests (venue_id, kind, amount, reference, status, actor_a, actor_b)
    VALUES (p_venue, p_kind, p_amount, 'sweep-' || gen_random_uuid()::text, 'awaiting_bank', p_actor_a, p_actor_b)
    RETURNING id INTO v_id;
    RETURN v_id;
END;
$$;

-- ============================================================================
-- Roles
-- ============================================================================

DO $$
BEGIN
    BEGIN
        CREATE ROLE exchange_ops NOLOGIN;
    EXCEPTION
        WHEN duplicate_object THEN NULL;
        WHEN insufficient_privilege THEN RAISE NOTICE 'skipping exchange_ops role creation';
    END;
END $$;

DO $$
BEGIN
    REVOKE ALL ON FUNCTION halt_clear(TEXT, TEXT, UUID) FROM PUBLIC, exchange_app, exchange_ops;
    REVOKE ALL ON FUNCTION fee_schedule_insert(TEXT, TEXT, INT, INT, INT, TIMESTAMPTZ, TIMESTAMPTZ, BOOLEAN, UUID)
        FROM PUBLIC, exchange_app, exchange_ops;

    REVOKE INSERT, UPDATE, DELETE ON fee_schedules FROM exchange_app;

    GRANT INSERT ON surveillance_alerts TO exchange_app;
    GRANT EXECUTE ON FUNCTION apply_market_status(TEXT, market_status, UUID, UUID, TEXT) TO exchange_app;
    GRANT EXECUTE ON FUNCTION circuit_check(TEXT) TO exchange_app;

    GRANT EXECUTE ON FUNCTION
        halt_clear(TEXT, TEXT, UUID, UUID),
        fee_schedule_propose(TEXT, TEXT, INT, INT, INT, TIMESTAMPTZ, TIMESTAMPTZ, UUID),
        fee_schedule_approve(UUID, UUID),
        sweep_request(TEXT, TEXT, NUMERIC, UUID, UUID),
        apply_account_status_edd(UUID, UUID, UUID, TEXT),
        book_halt(TEXT, UUID, UUID, BOOLEAN, TEXT),
        book_resume(TEXT, UUID, UUID),
        staff_bootstrap(TEXT, TEXT, TEXT, TEXT[], TEXT, TEXT, TEXT[]),
        staff_create(TEXT, TEXT, TEXT, UUID),
        staff_grant_role(UUID, staff_role, TEXT, UUID, UUID),
        procedure_insert(TEXT, TEXT, BYTEA, TEXT, TEXT, UUID, UUID),
        disclosure_publish(TEXT, TEXT, TEXT, TEXT, BYTEA, UUID, UUID, TEXT, TIMESTAMPTZ, UUID, UUID),
        incident_open(TEXT, TEXT, TEXT, BOOLEAN, TEXT, UUID),
        complaint_assign(UUID, UUID),
        complaint_resolve(UUID, UUID, TEXT, TEXT),
        surveillance_dispose(UUID, TEXT, TEXT, UUID),
        set_close_only(UUID, UUID, BOOLEAN)
        TO exchange_ops;

    GRANT SELECT, INSERT ON
        staff_sessions, staff_role_events, staff_auth_nonces,
        market_status_events, surveillance_alerts, surveillance_dispositions,
        complaints, complaint_events, procedure_versions, disclosures,
        regulatory_reports, incident_events, fee_proposals, sweep_requests,
        listing_filings, cancel_batches, circuit_breakers
        TO exchange_ops;
    GRANT SELECT ON incidents, venue_controls, surveillance_parameters, complaint_parameters TO exchange_ops;
    REVOKE UPDATE, DELETE ON
        ledger_entries, audit_log, surveillance_alerts, surveillance_dispositions,
        complaints, procedure_versions, disclosures, regulatory_reports, incident_events
        FROM exchange_ops, exchange_app;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping phase D grants';
END $$;
