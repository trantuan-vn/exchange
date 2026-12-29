-- Per-token chain declaration: network family, network id, contract, and one RPC URL per source.
-- Address issue, import, and signing follow the effective policy of that token.
-- The ledger and the observation tables keep their meaning.

ALTER TABLE asset_policies
    ADD COLUMN network_id TEXT NOT NULL DEFAULT 'sim',
    ADD COLUMN contract TEXT;

ALTER TABLE chain_sources
    ADD COLUMN rpc_url TEXT
        CHECK (rpc_url IS NULL OR (length(rpc_url) <= 512 AND rpc_url ~ '^https?://[^[:space:]]+$'));

-- Two sources of one token are two different endpoints.
CREATE UNIQUE INDEX chain_sources_rpc_unique
    ON chain_sources (venue_id, token_ticker, lower(rtrim(rpc_url, '/')))
    WHERE rpc_url IS NOT NULL;

-- Public derivation path below the cluster key. NULL on sim addresses.
ALTER TABLE custody_addresses ADD COLUMN key_path TEXT;

-- Public point of the MPC cluster. Written once by the signer. No share is stored here.
CREATE TABLE custody_public_keys (
    venue_id TEXT PRIMARY KEY REFERENCES venues (id),
    public_key BYTEA NOT NULL CHECK (octet_length(public_key) = 33),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Where each source's scan stands. All sources of a token start at the same height.
CREATE TABLE chain_scan_cursors (
    source_id UUID PRIMARY KEY REFERENCES chain_sources (id),
    start_height INT NOT NULL CHECK (start_height >= 0),
    -- Last scanned block; `start_height - 1` before the first one.
    height INT NOT NULL,
    block_hash TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- UTXO view of one source, used to build transactions and to net change out of spends.
CREATE TABLE chain_utxos (
    source_id UUID NOT NULL REFERENCES chain_sources (id),
    tx_hash TEXT NOT NULL,
    output_index INT NOT NULL CHECK (output_index >= 0),
    address TEXT NOT NULL,
    value NUMERIC(39, 0) NOT NULL CHECK (value > 0),
    block_height INT NOT NULL,
    coinbase BOOLEAN NOT NULL DEFAULT FALSE,
    spent_by TEXT,
    spent_height INT,
    PRIMARY KEY (source_id, tx_hash, output_index)
);
CREATE INDEX chain_utxos_spent ON chain_utxos (source_id, spent_by) WHERE spent_by IS NOT NULL;

-- Account view of one source at the scanned height. `gas_balance` is native coin for fees.
CREATE TABLE chain_accounts (
    source_id UUID NOT NULL REFERENCES chain_sources (id),
    address TEXT NOT NULL,
    balance NUMERIC(39, 0) NOT NULL CHECK (balance >= 0),
    gas_balance NUMERIC(39, 0) NOT NULL CHECK (gas_balance >= 0),
    nonce BIGINT NOT NULL CHECK (nonce >= 0),
    height INT NOT NULL,
    PRIMARY KEY (source_id, address)
);

-- Signed transactions of real chains. `id` is the attempt id or the wallet transfer id.
-- The signer writes the row with the signature; `custodyd` sends `raw`.
CREATE TABLE chain_signed_txs (
    id UUID PRIMARY KEY,
    venue_id TEXT NOT NULL REFERENCES venues (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    kind TEXT NOT NULL CHECK (kind IN ('withdrawal', 'wallet_transfer')),
    subject_id UUID NOT NULL,
    tx_hash TEXT NOT NULL UNIQUE,
    body BYTEA NOT NULL,
    raw BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX chain_signed_txs_token ON chain_signed_txs (venue_id, token_ticker, created_at);

-- After a reorg the same transaction is usually mined again in another block. Move rows whose
-- block is no longer the current one at its height to the block that holds the transaction now.
-- The old height may already hold a replacement block by then. Live rows never move.
CREATE OR REPLACE FUNCTION chain_event_relocate(p_source UUID, p_tx TEXT, p_block TEXT, p_height INT)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    UPDATE chain_observations o
    SET block_hash = p_block, block_height = p_height, tip_height = p_height
    WHERE o.source_id = p_source AND o.tx_hash = p_tx AND o.block_hash <> p_block
      AND (SELECT b.block_hash FROM chain_source_blocks b
           WHERE b.source_id = o.source_id AND b.height = o.block_height
           ORDER BY b.id DESC LIMIT 1) <> o.block_hash;
    UPDATE chain_spends sp
    SET block_hash = p_block, block_height = p_height
    WHERE sp.source_id = p_source AND sp.tx_hash = p_tx AND sp.block_hash <> p_block
      AND (SELECT b.block_hash FROM chain_source_blocks b
           WHERE b.source_id = sp.source_id AND b.height = sp.block_height
           ORDER BY b.id DESC LIMIT 1) <> sp.block_hash;
END;
$$;
REVOKE ALL ON FUNCTION chain_event_relocate(UUID, TEXT, TEXT, INT) FROM PUBLIC;

CREATE OR REPLACE FUNCTION asset_policies_chain()
RETURNS TRIGGER
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_prev asset_policies%ROWTYPE;
    v_decimals INT;
BEGIN
    IF NEW.network = 'bitcoin' THEN
        IF NEW.network_id NOT IN ('bitcoin-mainnet', 'bitcoin-testnet', 'bitcoin-testnet4',
                                  'bitcoin-signet', 'bitcoin-regtest')
            OR NEW.contract IS NOT NULL OR NEW.gas_atoms = 0 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        SELECT decimals INTO v_decimals FROM tokens WHERE ticker = NEW.token_ticker;
        IF v_decimals IS DISTINCT FROM 8 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    ELSIF NEW.network = 'evm' THEN
        IF NEW.network_id !~ '^eip155:[1-9][0-9]{0,14}$' OR NEW.gas_atoms = 0 THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF NEW.contract IS NULL THEN
            SELECT decimals INTO v_decimals FROM tokens WHERE ticker = NEW.token_ticker;
            IF v_decimals IS DISTINCT FROM 18 THEN
                RAISE EXCEPTION 'INVALID_PARAMETER';
            END IF;
        ELSIF NEW.contract !~ '^0x[0-9a-f]{40}$' OR NEW.requires_memo THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    ELSIF NEW.network = 'sim' THEN
        IF NEW.contract IS NOT NULL THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
    END IF;

    -- Once custody is open, or cluster addresses exist, the chain of the token is fixed.
    SELECT * INTO v_prev
    FROM asset_policies
    WHERE venue_id = NEW.venue_id AND token_ticker = NEW.token_ticker
    ORDER BY effective_at DESC
    LIMIT 1;
    IF FOUND
        AND (v_prev.network, v_prev.network_id, COALESCE(v_prev.contract, ''))
            IS DISTINCT FROM (NEW.network, NEW.network_id, COALESCE(NEW.contract, ''))
        AND (EXISTS (
            SELECT 1 FROM asset_controls
            WHERE venue_id = NEW.venue_id AND token_ticker = NEW.token_ticker
        ) OR EXISTS (
            SELECT 1 FROM custody_addresses
            WHERE venue_id = NEW.venue_id AND token_ticker = NEW.token_ticker AND key_path IS NOT NULL
        )) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER asset_policies_chain
BEFORE INSERT ON asset_policies
FOR EACH ROW
EXECUTE PROCEDURE asset_policies_chain();

-- Same door as the 24-argument form, plus the declaration. A missing `p_network` keeps the
-- declaration of the latest policy of the token, or `sim` for the first one.
CREATE OR REPLACE FUNCTION asset_policy_insert_pair(
    p_venue TEXT,
    p_token TEXT,
    p_confirm_credit INT,
    p_confirm_final INT,
    p_dust NUMERIC,
    p_min_withdrawal NUMERIC,
    p_gas NUMERIC,
    p_hot_tx NUMERIC,
    p_hot_daily NUMERIC,
    p_warm_tx NUMERIC,
    p_warm_daily NUMERIC,
    p_account_tx NUMERIC,
    p_account_daily NUMERIC,
    p_tolerance NUMERIC,
    p_max_age INT,
    p_memo BOOLEAN,
    p_pattern TEXT,
    p_min_sources INT,
    p_announced TIMESTAMPTZ,
    p_effective TIMESTAMPTZ,
    p_opening BOOLEAN,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT,
    p_network TEXT,
    p_network_id TEXT,
    p_contract TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_effective TIMESTAMPTZ;
    v_network asset_network;
    v_network_id TEXT;
    v_contract TEXT;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    IF NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_token) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_network_id := NULLIF(btrim(COALESCE(p_network_id, '')), '');
    v_contract := NULLIF(btrim(COALESCE(p_contract, '')), '');
    IF NULLIF(btrim(COALESCE(p_network, '')), '') IS NULL THEN
        IF v_network_id IS NOT NULL OR v_contract IS NOT NULL THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        SELECT network, network_id, contract INTO v_network, v_network_id, v_contract
        FROM asset_policies
        WHERE venue_id = p_venue AND token_ticker = p_token
        ORDER BY effective_at DESC
        LIMIT 1;
        IF NOT FOUND THEN
            v_network := 'sim';
            v_network_id := 'sim';
        END IF;
    ELSE
        BEGIN
            v_network := btrim(p_network)::asset_network;
        EXCEPTION
            WHEN invalid_text_representation THEN
                RAISE EXCEPTION 'INVALID_PARAMETER';
        END;
        IF v_network = 'sim' THEN
            v_network_id := COALESCE(v_network_id, 'sim');
            IF v_network_id <> 'sim' THEN
                RAISE EXCEPTION 'INVALID_PARAMETER';
            END IF;
        END IF;
        IF v_network_id IS NULL OR length(v_network_id) > 64 OR v_network_id !~ '^[A-Za-z0-9._:-]+$' THEN
            RAISE EXCEPTION 'INVALID_PARAMETER';
        END IF;
        IF v_contract IS NOT NULL THEN
            IF v_network = 'evm' THEN
                v_contract := lower(v_contract);
            ELSIF v_network <> 'other' OR length(v_contract) > 128 THEN
                RAISE EXCEPTION 'INVALID_PARAMETER';
            END IF;
        END IF;
    END IF;
    IF p_opening THEN
        v_effective := COALESCE(p_effective, CURRENT_TIMESTAMP);
    ELSE
        v_effective := ops_effective_at(p_effective);
    END IF;
    INSERT INTO asset_policies (
        venue_id, token_ticker, confirmations_credit, confirmations_final, dust_atoms,
        min_withdrawal_atoms, gas_atoms, hot_per_tx, hot_daily, warm_per_tx, warm_daily,
        account_per_tx, account_daily, recon_tolerance_atoms, recon_max_age_seconds,
        requires_memo, address_pattern, min_sources, announced_at, effective_at, opening, created_by,
        network, network_id, contract
    ) VALUES (
        p_venue, p_token, p_confirm_credit, p_confirm_final, p_dust, p_min_withdrawal, p_gas,
        p_hot_tx, p_hot_daily, p_warm_tx, p_warm_daily, p_account_tx, p_account_daily,
        COALESCE(p_tolerance, 0), COALESCE(p_max_age, 3600), COALESCE(p_memo, FALSE), p_pattern,
        COALESCE(p_min_sources, 2), COALESCE(p_announced, CURRENT_TIMESTAMP), v_effective,
        COALESCE(p_opening, FALSE), p_actor_a, v_network, v_network_id, v_contract
    ) RETURNING id INTO v_id;
    PERFORM audit_staff(p_actor_a, 'asset_policies', jsonb_build_object(
        'id', v_id, 'token', p_token, 'network', v_network, 'network_id', v_network_id,
        'contract', v_contract, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
END;
$$;

-- The 24-argument form now goes through the same path, so it keeps the token's declaration.
CREATE OR REPLACE FUNCTION asset_policy_insert_pair(
    p_venue TEXT,
    p_token TEXT,
    p_confirm_credit INT,
    p_confirm_final INT,
    p_dust NUMERIC,
    p_min_withdrawal NUMERIC,
    p_gas NUMERIC,
    p_hot_tx NUMERIC,
    p_hot_daily NUMERIC,
    p_warm_tx NUMERIC,
    p_warm_daily NUMERIC,
    p_account_tx NUMERIC,
    p_account_daily NUMERIC,
    p_tolerance NUMERIC,
    p_max_age INT,
    p_memo BOOLEAN,
    p_pattern TEXT,
    p_min_sources INT,
    p_announced TIMESTAMPTZ,
    p_effective TIMESTAMPTZ,
    p_opening BOOLEAN,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE sql
SECURITY DEFINER
SET search_path = public
AS $$
    SELECT asset_policy_insert_pair(
        p_venue, p_token, p_confirm_credit, p_confirm_final, p_dust, p_min_withdrawal, p_gas,
        p_hot_tx, p_hot_daily, p_warm_tx, p_warm_daily, p_account_tx, p_account_daily,
        p_tolerance, p_max_age, p_memo, p_pattern, p_min_sources, p_announced, p_effective,
        p_opening, p_actor_a, p_actor_b, p_reason, NULL::TEXT, NULL::TEXT, NULL::TEXT);
$$;

CREATE OR REPLACE FUNCTION chain_source_insert_ops(
    p_venue TEXT,
    p_token TEXT,
    p_name TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT,
    p_rpc_url TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
    v_name TEXT;
    v_rpc TEXT;
    v_network asset_network;
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'market', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'reconciliation', NULL);
    IF p_token IS NULL OR p_token = 'VND' OR NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_token) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_name := btrim(COALESCE(p_name, ''));
    IF v_name = '' OR length(v_name) > 64 OR v_name !~ '^[A-Za-z0-9._-]+$' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_rpc := NULLIF(btrim(COALESCE(p_rpc_url, '')), '');
    IF v_rpc IS NOT NULL AND (length(v_rpc) > 512 OR v_rpc !~ '^https?://[^[:space:]]+$') THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    SELECT network INTO v_network
    FROM asset_policies
    WHERE venue_id = p_venue AND token_ticker = p_token AND effective_at <= CURRENT_TIMESTAMP
    ORDER BY effective_at DESC
    LIMIT 1;
    IF v_rpc IS NULL AND v_network IN ('bitcoin', 'evm') THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    INSERT INTO chain_sources (venue_id, token_ticker, name, rpc_url)
    VALUES (p_venue, p_token, v_name, v_rpc)
    RETURNING id INTO v_id;
    -- The URL may carry credentials, so the audit row only says whether one was given.
    PERFORM audit_staff(p_actor_a, 'chain_source_insert', jsonb_build_object(
        'id', v_id, 'token', p_token, 'name', v_name, 'rpc', v_rpc IS NOT NULL,
        'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
EXCEPTION
    WHEN unique_violation THEN
        RAISE EXCEPTION 'COMMAND_CONFLICT';
END;
$$;

CREATE OR REPLACE FUNCTION chain_source_insert_ops(
    p_venue TEXT,
    p_token TEXT,
    p_name TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS UUID
LANGUAGE sql
SECURITY DEFINER
SET search_path = public
AS $$
    SELECT chain_source_insert_ops(p_venue, p_token, p_name, p_actor_a, p_actor_b, p_reason, NULL::TEXT);
$$;

-- The caller has checked that `p_address` is the cluster address at `p_key_path`.
CREATE OR REPLACE FUNCTION operating_address_insert_ops(
    p_venue TEXT,
    p_token TEXT,
    p_tier wallet_tier,
    p_address TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT,
    p_key_path TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_id UUID;
BEGIN
    v_id := operating_address_insert_ops(p_venue, p_token, p_tier, p_address, p_actor_a, p_actor_b, p_reason);
    IF p_key_path IS NOT NULL THEN
        UPDATE custody_addresses SET key_path = p_key_path WHERE id = v_id;
    END IF;
    RETURN v_id;
END;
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
    IF v_policy.network NOT IN ('sim', 'bitcoin', 'evm') OR EXISTS (
        -- A scheduled policy must not move the token to another chain after it opens.
        SELECT 1 FROM asset_policies
        WHERE venue_id = p_venue_id AND token_ticker = p_token AND effective_at > v_policy.effective_at
          AND (network, network_id, COALESCE(contract, ''))
              IS DISTINCT FROM (v_policy.network, v_policy.network_id, COALESCE(v_policy.contract, ''))
    ) THEN
        RAISE EXCEPTION 'CUSTODY_INCOMPLETE';
    END IF;
    IF v_policy.network IN ('bitcoin', 'evm') AND (
        EXISTS (
            SELECT 1 FROM chain_sources
            WHERE venue_id = p_venue_id AND token_ticker = p_token AND rpc_url IS NULL
        )
        OR NOT EXISTS (SELECT 1 FROM custody_public_keys WHERE venue_id = p_venue_id)
        OR EXISTS (
            SELECT 1 FROM custody_addresses
            WHERE venue_id = p_venue_id AND token_ticker = p_token AND active AND key_path IS NULL
        )
    ) THEN
        RAISE EXCEPTION 'CUSTODY_INCOMPLETE';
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
        -- Older policy inserts wrote a closed controls row and no halt. That is not a recon halt.
        IF NOT v_controls.withdrawals_enabled
            AND NOT v_controls.credits_enabled
            AND NOT EXISTS (
                SELECT 1 FROM halt_events
                WHERE venue_id = p_venue_id AND token_ticker = p_token
            ) THEN
            UPDATE asset_controls
            SET withdrawals_enabled = TRUE, credits_enabled = TRUE
            WHERE venue_id = p_venue_id AND token_ticker = p_token;
            INSERT INTO halt_events (venue_id, token_ticker, withdrawals_enabled, credits_enabled, reason, actor_staff_id)
            VALUES (p_venue_id, p_token, TRUE, TRUE, 'custody_enabled', p_actor);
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

DO $$
DECLARE
    v_role TEXT;
BEGIN
    FOREACH v_role IN ARRAY ARRAY['exchange_app', 'exchange_ops'] LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = v_role) THEN
            EXECUTE format('GRANT EXECUTE ON FUNCTION
                asset_policy_insert_pair(TEXT, TEXT, INT, INT, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, NUMERIC, INT, BOOLEAN, TEXT, INT, TIMESTAMPTZ, TIMESTAMPTZ, BOOLEAN, UUID, UUID, TEXT, TEXT, TEXT, TEXT),
                chain_source_insert_ops(TEXT, TEXT, TEXT, UUID, UUID, TEXT, TEXT),
                operating_address_insert_ops(TEXT, TEXT, wallet_tier, TEXT, UUID, UUID, TEXT, TEXT)
                TO %I', v_role);
            EXECUTE format('GRANT SELECT ON custody_public_keys TO %I', v_role);
        END IF;
    END LOOP;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_custody') THEN
        GRANT SELECT ON custody_public_keys, chain_signed_txs TO exchange_custody;
        GRANT EXECUTE ON FUNCTION chain_event_relocate(UUID, TEXT, TEXT, INT) TO exchange_custody;
        GRANT SELECT, INSERT, UPDATE, DELETE ON chain_scan_cursors, chain_utxos, chain_accounts
            TO exchange_custody;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_signer') THEN
        GRANT SELECT, INSERT ON custody_public_keys, chain_signed_txs TO exchange_signer;
        GRANT SELECT ON chain_sources, chain_scan_cursors, chain_utxos, chain_accounts,
            chain_transfers, chain_observations, chain_spends, chain_source_blocks, chain_source_tips
            TO exchange_signer;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping chain declare grants';
END $$;
