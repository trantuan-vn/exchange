-- Phase F: one sealed database, one book. Does not insert an `intl` venue.
-- Existing `api_keys` stays; venue_id is already on that table.

CREATE TYPE venue_regime AS ENUM ('internal', 'vn', 'licensed_foreign');
CREATE TYPE quote_kind AS ENUM ('crypto', 'fiat');

ALTER TABLE venues
    ADD COLUMN regime venue_regime NOT NULL DEFAULT 'internal',
    ADD COLUMN quote_ticker TEXT,
    ADD COLUMN quote_kind quote_kind,
    ADD COLUMN quote_decimals INT,
    ADD COLUMN data_region TEXT,
    ADD COLUMN retention_years INT,
    ADD COLUMN sealed_at TIMESTAMPTZ;

UPDATE venues
SET regime = 'vn',
    quote_ticker = 'VND',
    quote_kind = 'fiat',
    quote_decimals = 0,
    data_region = 'vn',
    retention_years = 10
WHERE id = 'vn';

ALTER TABLE venues
    ADD CONSTRAINT venues_vn_profile CHECK (
        regime <> 'vn'
        OR (
            quote_ticker = 'VND'
            AND quote_kind = 'fiat'
            AND quote_decimals = 0
            AND data_region = 'vn'
            AND retention_years = 10
        )
    ),
    ADD CONSTRAINT venues_foreign_profile CHECK (
        regime <> 'licensed_foreign'
        OR (
            quote_ticker IS NOT NULL
            AND quote_kind IS NOT NULL
            AND quote_decimals BETWEEN 0 AND 18
            AND data_region IS NOT NULL
            AND char_length(data_region) BETWEEN 2 AND 32
            AND retention_years BETWEEN 1 AND 100
        )
    );

CREATE OR REPLACE FUNCTION venues_profile_locked()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF OLD.sealed_at IS NOT NULL AND (
        NEW.regime IS DISTINCT FROM OLD.regime
        OR NEW.quote_ticker IS DISTINCT FROM OLD.quote_ticker
        OR NEW.quote_kind IS DISTINCT FROM OLD.quote_kind
        OR NEW.quote_decimals IS DISTINCT FROM OLD.quote_decimals
        OR NEW.data_region IS DISTINCT FROM OLD.data_region
        OR NEW.retention_years IS DISTINCT FROM OLD.retention_years
        OR NEW.sealed_at IS DISTINCT FROM OLD.sealed_at
    ) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER venues_profile_locked
BEFORE UPDATE ON venues
FOR EACH ROW
EXECUTE PROCEDURE venues_profile_locked();

CREATE OR REPLACE FUNCTION tokens_quote_decimals_locked()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.decimals IS DISTINCT FROM OLD.decimals AND EXISTS (
        SELECT 1 FROM venues
        WHERE sealed_at IS NOT NULL
          AND quote_ticker = NEW.ticker
          AND quote_decimals IS DISTINCT FROM NEW.decimals
    ) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER tokens_quote_decimals_locked
BEFORE UPDATE OF decimals ON tokens
FOR EACH ROW
EXECUTE PROCEDURE tokens_quote_decimals_locked();

ALTER TABLE sessions
    ADD COLUMN venue_id TEXT REFERENCES venues (id);

UPDATE sessions AS s
SET venue_id = a.venue_id
FROM accounts AS a
WHERE a.id = s.account_id;

DELETE FROM sessions WHERE venue_id IS NULL;

ALTER TABLE sessions
    ALTER COLUMN venue_id SET NOT NULL;

ALTER TABLE staff_sessions
    ADD COLUMN venue_id TEXT REFERENCES venues (id);

UPDATE staff_sessions AS s
SET venue_id = m.venue_id
FROM staff_members AS m
WHERE m.id = s.staff_id;

DELETE FROM staff_sessions WHERE venue_id IS NULL;

ALTER TABLE staff_sessions
    ALTER COLUMN venue_id SET NOT NULL;

ALTER TABLE api_keys
    ADD COLUMN key_hash BYTEA,
    ADD COLUMN prefix TEXT,
    ADD COLUMN can_withdraw BOOLEAN NOT NULL DEFAULT FALSE;

CREATE UNIQUE INDEX api_keys_key_hash ON api_keys (key_hash) WHERE key_hash IS NOT NULL;

DO $$
DECLARE
    constraint_name TEXT;
BEGIN
    FOR constraint_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'api_keys'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) ILIKE '%can_read%'
          AND pg_get_constraintdef(oid) NOT ILIKE '%ip_allowlist%'
    LOOP
        EXECUTE format('ALTER TABLE api_keys DROP CONSTRAINT %I', constraint_name);
    END LOOP;
END $$;

ALTER TABLE api_keys
    ADD CONSTRAINT api_keys_permissions CHECK (can_read OR can_trade OR can_withdraw);

CREATE TABLE tax_policies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    bps INT NOT NULL CHECK (bps BETWEEN 0 AND 10000),
    effective_at TIMESTAMPTZ NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    CHECK (actor_a <> actor_b),
    UNIQUE (venue_id, effective_at)
);

CREATE OR REPLACE FUNCTION tax_policies_regime()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_regime venue_regime;
BEGIN
    SELECT regime INTO v_regime FROM venues WHERE id = NEW.venue_id;
    IF v_regime = 'vn' THEN
        RAISE EXCEPTION 'TAX_REGIME';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER tax_policies_regime
BEFORE INSERT ON tax_policies
FOR EACH ROW
EXECUTE PROCEDURE tax_policies_regime();

CREATE TABLE kyc_requirements (
    venue_id TEXT NOT NULL REFERENCES venues (id),
    party_kind TEXT NOT NULL,
    required_fields TEXT[] NOT NULL,
    required_documents TEXT[] NOT NULL,
    PRIMARY KEY (venue_id, party_kind)
);

CREATE TABLE data_transfer_consents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    destination_venue TEXT NOT NULL CHECK (destination_venue <> venue_id),
    statement_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revoked_at TIMESTAMPTZ
);

CREATE TABLE kyc_exports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    consent_id UUID NOT NULL REFERENCES data_transfer_consents (id),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    package_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE kyc_imports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    source_venue TEXT NOT NULL,
    source_export_id UUID NOT NULL,
    package_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, source_venue, source_export_id)
);

CREATE TABLE liquidity_permits (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    mode TEXT NOT NULL CHECK (mode IN ('house_only', 'external_reference')),
    license_clause_ref TEXT NOT NULL CHECK (char_length(license_clause_ref) BETWEEN 4 AND 128),
    effective_at TIMESTAMPTZ NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    CHECK (actor_a <> actor_b)
);

CREATE OR REPLACE FUNCTION liquidity_permits_vn()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_regime venue_regime;
BEGIN
    SELECT regime INTO v_regime FROM venues WHERE id = NEW.venue_id;
    IF NEW.mode = 'external_reference' AND v_regime = 'vn' THEN
        RAISE EXCEPTION 'MIRROR_FORBIDDEN';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER liquidity_permits_vn
BEFORE INSERT ON liquidity_permits
FOR EACH ROW
EXECUTE PROCEDURE liquidity_permits_vn();

CREATE TABLE foreign_authorizations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    license_ref TEXT,
    region_attestation_ref TEXT,
    cold_key_ref TEXT,
    pentest_ref TEXT,
    log_sink_ref TEXT,
    fiat_rail_ref TEXT,
    test_fixture BOOLEAN NOT NULL DEFAULT FALSE,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (license_ref IS NULL OR char_length(license_ref) BETWEEN 4 AND 128),
    CHECK (region_attestation_ref IS NULL OR char_length(region_attestation_ref) BETWEEN 4 AND 128),
    CHECK (cold_key_ref IS NULL OR char_length(cold_key_ref) BETWEEN 4 AND 128),
    CHECK (pentest_ref IS NULL OR char_length(pentest_ref) BETWEEN 4 AND 128),
    CHECK (log_sink_ref IS NULL OR char_length(log_sink_ref) BETWEEN 4 AND 128),
    CHECK (fiat_rail_ref IS NULL OR char_length(fiat_rail_ref) BETWEEN 4 AND 128)
);

CREATE TABLE local_reports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    month DATE NOT NULL,
    body JSONB NOT NULL,
    content_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE OR REPLACE FUNCTION markets_profile_quote()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_regime venue_regime;
    v_quote TEXT;
BEGIN
    SELECT regime, quote_ticker INTO v_regime, v_quote FROM venues WHERE id = NEW.venue_id;
    IF v_regime = 'licensed_foreign' THEN
        IF NEW.quote_ticker IS DISTINCT FROM v_quote THEN
            RAISE EXCEPTION 'QUOTE_NOT_PROFILE';
        END IF;
        IF NEW.base_ticker = NEW.quote_ticker THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF NEW.investor_scope::text = 'foreign_only' THEN
            RAISE EXCEPTION 'SCOPE_VN_ONLY';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER markets_profile_quote
BEFORE INSERT OR UPDATE ON markets
FOR EACH ROW
EXECUTE PROCEDURE markets_profile_quote();

CREATE OR REPLACE FUNCTION bank_rail_token()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    v_kind quote_kind;
BEGIN
    IF NEW.account IN ('bank_client', 'bank_house', 'bank_fee_tax') THEN
        SELECT quote_kind INTO v_kind FROM venues WHERE id = NEW.venue_id;
        IF v_kind = 'crypto' THEN
            RAISE EXCEPTION 'REGIME_RAIL';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER bank_rail_token
BEFORE INSERT ON ledger_entries
FOR EACH ROW
EXECUTE PROCEDURE bank_rail_token();

CREATE OR REPLACE FUNCTION venue_drop_if_clean(p_id TEXT)
RETURNS VOID
LANGUAGE plpgsql
AS $$
DECLARE
    r RECORD;
BEGIN
    IF EXISTS (SELECT 1 FROM accounts WHERE venue_id = p_id)
       OR EXISTS (SELECT 1 FROM ledger_entries WHERE venue_id = p_id)
       OR EXISTS (SELECT 1 FROM markets WHERE venue_id = p_id)
       OR EXISTS (SELECT 1 FROM staff_members WHERE venue_id = p_id AND NOT is_system)
    THEN
        RAISE EXCEPTION 'VENUE_DIRTY';
    END IF;
    FOR r IN
        SELECT c.conrelid::regclass AS tbl
        FROM pg_constraint c
        JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
        WHERE c.confrelid = 'venues'::regclass
          AND c.contype = 'f'
          AND a.attname = 'venue_id'
          AND c.conrelid <> 'venues'::regclass
    LOOP
        EXECUTE format('DELETE FROM %s WHERE venue_id = $1', r.tbl) USING p_id;
    END LOOP;
    DELETE FROM venues WHERE id = p_id;
END;
$$;

CREATE OR REPLACE FUNCTION venue_seal(
    p_target TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_quote_ticker TEXT,
    p_quote_kind quote_kind,
    p_quote_decimals INT,
    p_data_region TEXT,
    p_retention INT
) RETURNS JSONB
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_other TEXT;
    v_decimals INT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM staff_members WHERE id = p_actor_a AND venue_id = p_target AND NOT is_system
    ) OR NOT EXISTS (
        SELECT 1 FROM staff_members WHERE id = p_actor_b AND venue_id = p_target AND NOT is_system
    ) THEN
        RAISE EXCEPTION 'ROLE_FORBIDDEN';
    END IF;
    IF p_target = 'vn' THEN
        IF p_quote_ticker IS NOT NULL OR p_quote_kind IS NOT NULL OR p_quote_decimals IS NOT NULL
           OR p_data_region IS NOT NULL OR p_retention IS NOT NULL THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF EXISTS (SELECT 1 FROM venues WHERE id = 'vn' AND sealed_at IS NOT NULL) THEN
            RETURN jsonb_build_object('venue_id', 'vn', 'sealed', TRUE);
        END IF;
        FOR v_other IN SELECT id FROM venues WHERE id <> 'vn' LOOP
            PERFORM venue_drop_if_clean(v_other);
        END LOOP;
        UPDATE venues SET sealed_at = CURRENT_TIMESTAMP WHERE id = 'vn' AND sealed_at IS NULL;
        RETURN jsonb_build_object('venue_id', 'vn', 'sealed', TRUE);
    END IF;
    IF p_target IS NULL OR p_target !~ '^[a-z][a-z0-9_]{1,15}$'
       OR p_target IN ('internal', 'vn', 'null', 'test') THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF EXISTS (SELECT 1 FROM venues WHERE sealed_at IS NOT NULL) THEN
        IF EXISTS (SELECT 1 FROM venues WHERE id = p_target AND sealed_at IS NOT NULL)
           AND (SELECT COUNT(*) FROM venues) = 1 THEN
            RETURN jsonb_build_object('venue_id', p_target, 'sealed', TRUE);
        END IF;
        RAISE EXCEPTION 'VENUE_DIRTY';
    END IF;
    SELECT decimals INTO v_decimals FROM tokens WHERE ticker = p_quote_ticker;
    IF v_decimals IS NULL OR v_decimals IS DISTINCT FROM p_quote_decimals
       OR p_quote_decimals IS NULL OR p_quote_decimals < 0 OR p_quote_decimals > 18
       OR p_quote_kind IS NULL
       OR p_data_region IS NULL OR char_length(p_data_region) < 2 OR char_length(p_data_region) > 32
       OR p_retention IS NULL OR p_retention < 1 OR p_retention > 100 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO venues (id) VALUES (p_target) ON CONFLICT (id) DO NOTHING;
    UPDATE venues
    SET regime = 'licensed_foreign',
        quote_ticker = p_quote_ticker,
        quote_kind = p_quote_kind,
        quote_decimals = p_quote_decimals,
        data_region = p_data_region,
        retention_years = p_retention
    WHERE id = p_target;
    INSERT INTO venue_controls (venue_id, trading_halted, issuance_enabled, house_enabled)
    VALUES (p_target, FALSE, FALSE, FALSE)
    ON CONFLICT (venue_id) DO NOTHING;
    INSERT INTO venue_risk_caps (
        venue_id, max_order_quote, max_open_orders, max_orders_per_minute,
        max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s
    )
    SELECT p_target, max_order_quote, max_open_orders, max_orders_per_minute,
           max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s
    FROM venue_risk_caps WHERE venue_id = 'internal'
    ON CONFLICT (venue_id) DO NOTHING;
    INSERT INTO kyc_requirements (venue_id, party_kind, required_fields, required_documents)
    VALUES
        (p_target, 'foreign_individual',
         ARRAY['full_name', 'date_of_birth', 'nationality', 'address', 'passport_number'],
         ARRAY['passport']),
        (p_target, 'foreign_organization',
         ARRAY['legal_name', 'registration_number', 'address', 'representative_name', 'representative_id'],
         ARRAY['registration', 'resolution'])
    ON CONFLICT (venue_id, party_kind) DO NOTHING;
    FOR v_other IN SELECT id FROM venues WHERE id <> p_target LOOP
        PERFORM venue_drop_if_clean(v_other);
    END LOOP;
    UPDATE venues SET sealed_at = CURRENT_TIMESTAMP WHERE id = p_target AND sealed_at IS NULL;
    RETURN jsonb_build_object('venue_id', p_target, 'sealed', TRUE);
END;
$$;

-- Local vn database init. Not granted to the application role.
CREATE OR REPLACE FUNCTION venue_seal_bootstrap_vn()
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_other TEXT;
BEGIN
    IF EXISTS (SELECT 1 FROM venues WHERE id = 'vn' AND sealed_at IS NOT NULL)
       AND (SELECT COUNT(*) FROM venues) = 1 THEN
        RETURN;
    END IF;
    FOR v_other IN SELECT id FROM venues WHERE id <> 'vn' LOOP
        PERFORM venue_drop_if_clean(v_other);
    END LOOP;
    UPDATE venues SET sealed_at = CURRENT_TIMESTAMP WHERE id = 'vn' AND sealed_at IS NULL;
END;
$$;

CREATE OR REPLACE FUNCTION foreign_arm(
    p_venue TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_accept_fixture BOOLEAN
) RETURNS JSONB
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_regime venue_regime;
    v_kind quote_kind;
    v_row foreign_authorizations%ROWTYPE;
    v_ready TEXT[] := ARRAY[]::TEXT[];
    v_market TEXT;
BEGIN
    SELECT regime, quote_kind INTO v_regime, v_kind FROM venues WHERE id = p_venue;
    IF v_regime IS DISTINCT FROM 'licensed_foreign' THEN
        RAISE EXCEPTION 'REGIME_GATE';
    END IF;
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    SELECT * INTO v_row
    FROM foreign_authorizations
    WHERE venue_id = p_venue
      AND (COALESCE(p_accept_fixture, FALSE) OR NOT test_fixture)
    ORDER BY created_at DESC
    LIMIT 1;
    IF NOT FOUND OR v_row.license_ref IS NULL THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'license';
    END IF;
    v_ready := array_append(v_ready, 'license');
    IF v_row.region_attestation_ref IS NULL THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'region';
    END IF;
    v_ready := array_append(v_ready, 'region');
    IF v_row.cold_key_ref IS NULL THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'cold_key';
    END IF;
    v_ready := array_append(v_ready, 'cold_key');
    IF v_row.pentest_ref IS NULL THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'pentest';
    END IF;
    v_ready := array_append(v_ready, 'pentest');
    IF v_row.log_sink_ref IS NULL THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'logs';
    END IF;
    v_ready := array_append(v_ready, 'logs');
    IF v_kind = 'fiat' AND v_row.fiat_rail_ref IS NULL THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'rail';
    END IF;
    IF v_kind IS NULL THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'rail';
    END IF;
    v_ready := array_append(v_ready, 'rail');
    IF NOT EXISTS (
        SELECT 1 FROM venues v
        JOIN tokens t ON t.ticker = v.quote_ticker
        WHERE v.id = p_venue AND v.sealed_at IS NOT NULL AND t.decimals = v.quote_decimals
    ) THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'profile';
    END IF;
    v_ready := array_append(v_ready, 'profile');
    IF (SELECT COUNT(*) FROM kyc_requirements WHERE venue_id = p_venue
        AND party_kind IN ('foreign_individual', 'foreign_organization')) < 2 THEN
        RAISE EXCEPTION 'FOREIGN_BLOCKED' USING DETAIL = 'kyc';
    END IF;
    v_ready := array_append(v_ready, 'kyc');
    UPDATE venue_controls
    SET pilot_open = TRUE,
        pilot_opened_at = COALESCE(pilot_opened_at, CURRENT_TIMESTAMP)
    WHERE venue_id = p_venue;
    FOR v_market IN
        SELECT id FROM markets
        WHERE venue_id = p_venue AND status IN ('trading', 'post_only')
    LOOP
        UPDATE markets SET status = 'halt' WHERE id = v_market;
        INSERT INTO market_status_events (market_id, status, reason, actor_a, actor_b)
        VALUES (v_market, 'halt', 'foreign_arm', p_actor_a, p_actor_b);
    END LOOP;
    INSERT INTO audit_log (actor_staff_id, action, detail)
    VALUES (p_actor_a, 'foreign_armed', jsonb_build_object('ready', to_jsonb(v_ready)));
    RETURN jsonb_build_object('pilot_open', TRUE);
END;
$$;

CREATE OR REPLACE FUNCTION api_key_revoke(p_id UUID, p_account UUID, p_venue TEXT)
RETURNS TIMESTAMPTZ
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_at TIMESTAMPTZ;
BEGIN
    UPDATE api_keys
    SET revoked_at = COALESCE(revoked_at, CURRENT_TIMESTAMP)
    WHERE id = p_id AND account_id = p_account AND venue_id = p_venue
    RETURNING revoked_at INTO v_at;
    RETURN v_at;
END;
$$;

CREATE OR REPLACE FUNCTION api_key_touch(p_id UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    UPDATE api_keys SET last_used_at = CURRENT_TIMESTAMP WHERE id = p_id;
END;
$$;

CREATE OR REPLACE FUNCTION api_key_set_withdraw(p_id UUID, p_account UUID, p_venue TEXT)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    UPDATE api_keys
    SET can_withdraw = TRUE
    WHERE id = p_id AND account_id = p_account AND venue_id = p_venue AND revoked_at IS NULL;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'UNAUTHENTICATED';
    END IF;
END;
$$;

CREATE OR REPLACE FUNCTION consent_revoke(p_id UUID, p_account UUID, p_venue TEXT)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    UPDATE data_transfer_consents
    SET revoked_at = COALESCE(revoked_at, CURRENT_TIMESTAMP)
    WHERE id = p_id AND account_id = p_account AND venue_id = p_venue;
END;
$$;

REVOKE ALL ON FUNCTION venue_seal_bootstrap_vn() FROM PUBLIC;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        REVOKE UPDATE ON api_keys FROM exchange_app;
        GRANT EXECUTE ON FUNCTION api_key_revoke(UUID, UUID, TEXT) TO exchange_app;
        GRANT EXECUTE ON FUNCTION api_key_touch(UUID) TO exchange_app;
        GRANT EXECUTE ON FUNCTION api_key_set_withdraw(UUID, UUID, TEXT) TO exchange_app;
        GRANT EXECUTE ON FUNCTION venue_seal(TEXT, UUID, UUID, TEXT, quote_kind, INT, TEXT, INT) TO exchange_app;
        GRANT EXECUTE ON FUNCTION foreign_arm(TEXT, UUID, UUID, BOOLEAN) TO exchange_app;
        GRANT EXECUTE ON FUNCTION consent_revoke(UUID, UUID, TEXT) TO exchange_app;
        GRANT SELECT, INSERT ON tax_policies, kyc_requirements, data_transfer_consents,
            kyc_exports, kyc_imports, liquidity_permits, foreign_authorizations, local_reports
            TO exchange_app;
        REVOKE UPDATE, DELETE ON tax_policies, data_transfer_consents, kyc_exports, kyc_imports,
            liquidity_permits, foreign_authorizations, venues FROM exchange_app;
    END IF;
END $$;
