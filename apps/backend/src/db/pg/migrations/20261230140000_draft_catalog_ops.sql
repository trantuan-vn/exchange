-- Correct or remove a token or market that was never opened and has no data.
-- Same two seats as creating one: `legal` then `market`.

-- Before and after values live here because audit_log refuses long digit runs
-- such as an 18-decimal lot size. `init_exchange` skips every key listed here.
CREATE TABLE catalog_draft_events (
    id BIGSERIAL PRIMARY KEY,
    venue_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('token', 'market')),
    key TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('edit', 'remove')),
    before JSONB NOT NULL,
    after JSONB,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    reason TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);
CREATE INDEX catalog_draft_events_key ON catalog_draft_events (kind, key);

-- First table, other than `p_skip`, holding a row that points at `p_key`.
-- Reading the foreign keys keeps tables added later covered.
CREATE OR REPLACE FUNCTION catalog_reference(p_parent REGCLASS, p_key TEXT, p_skip TEXT[])
RETURNS TEXT
LANGUAGE plpgsql
STABLE
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    r RECORD;
    v_found BOOLEAN;
BEGIN
    FOR r IN
        SELECT DISTINCT c.conrelid::regclass AS tbl, cl.relname::text AS name, a.attname::text AS col,
               cl.relname IN ('ledger_entries', 'balance_projections', 'orders', 'trades',
                              'engine_events', 'market_seq', 'tax_lots') AS heavy
        FROM pg_constraint c
        JOIN pg_class cl ON cl.oid = c.conrelid
        JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1]
        WHERE c.contype = 'f' AND c.confrelid = p_parent AND c.conparentid = 0
          AND cl.relname::text <> ALL (p_skip)
        ORDER BY heavy, name
    LOOP
        EXECUTE format('SELECT EXISTS (SELECT 1 FROM %s WHERE %I = $1)', r.tbl, r.col)
            INTO v_found USING p_key;
        IF v_found THEN
            RETURN r.name;
        END IF;
        IF r.heavy AND to_regclass(format('archive.%I', r.name)) IS NOT NULL THEN
            EXECUTE format('SELECT EXISTS (SELECT 1 FROM archive.%I WHERE %I = $1)', r.name, r.col)
                INTO v_found USING p_key;
            IF v_found THEN
                RETURN r.name;
            END IF;
        END IF;
    END LOOP;
    RETURN NULL;
END;
$$;

-- NULL when the market is still a draft, otherwise what holds it.
CREATE OR REPLACE FUNCTION market_draft_blocker(p_market TEXT)
RETURNS TEXT
LANGUAGE plpgsql
STABLE
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_market markets%ROWTYPE;
    v_ref TEXT;
BEGIN
    SELECT * INTO v_market FROM markets WHERE id = p_market;
    IF NOT FOUND THEN
        RETURN 'missing';
    END IF;
    IF v_market.status <> 'pending_notice' THEN
        RETURN 'opened';
    END IF;
    IF v_market.listing_notice_id IS NOT NULL THEN
        RETURN 'listing_notices';
    END IF;
    v_ref := catalog_reference('markets'::regclass, p_market,
        ARRAY['market_param_events', 'circuit_breakers', 'market_risk']);
    IF v_ref IS NOT NULL THEN
        RETURN v_ref;
    END IF;
    IF EXISTS (SELECT 1 FROM bot_backtests WHERE request->>'market_id' = p_market) THEN
        RETURN 'bot_backtests';
    END IF;
    RETURN NULL;
END;
$$;

-- NULL when the token and every market using it are still drafts.
CREATE OR REPLACE FUNCTION token_draft_blocker(p_ticker TEXT)
RETURNS TEXT
LANGUAGE plpgsql
STABLE
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_market TEXT;
    v_ref TEXT;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_ticker) THEN
        RETURN 'missing';
    END IF;
    IF p_ticker = 'VND' OR EXISTS (SELECT 1 FROM venues WHERE quote_ticker = p_ticker) THEN
        RETURN 'venue_quote';
    END IF;
    FOR v_market IN
        SELECT id FROM markets WHERE base_ticker = p_ticker OR quote_ticker = p_ticker ORDER BY id
    LOOP
        IF market_draft_blocker(v_market) IS NOT NULL THEN
            RETURN 'markets';
        END IF;
    END LOOP;
    v_ref := catalog_reference('tokens'::regclass, p_ticker, ARRAY['markets']);
    RETURN v_ref;
END;
$$;

CREATE OR REPLACE FUNCTION catalog_draft_gate(p_venue TEXT, p_actor_a UUID, p_actor_b UUID, p_reason TEXT)
RETURNS VOID
LANGUAGE plpgsql
SET search_path = public
AS $$
BEGIN
    IF p_actor_a = p_actor_b THEN
        RAISE EXCEPTION 'SELF_APPROVAL';
    END IF;
    PERFORM ops_reason_ok(p_reason);
    PERFORM assert_staff(p_actor_a, p_venue, 'legal', NULL);
    PERFORM assert_staff(p_actor_b, p_venue, 'market', NULL);
END;
$$;

-- Move a draft market to another id with its draft settings.
CREATE OR REPLACE FUNCTION market_draft_rekey(p_old TEXT, p_new TEXT, p_base TEXT, p_quote TEXT)
RETURNS VOID
LANGUAGE plpgsql
SET search_path = public
AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM markets WHERE id = p_new) THEN
        RAISE EXCEPTION 'MARKET_EXISTS';
    END IF;
    INSERT INTO markets (
        id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
        maker_fee_bps, taker_fee_bps, max_slippage_bps, venue_id, investor_scope, status
    )
    SELECT p_new, p_base, p_quote, tick_size, lot_size, min_size,
           maker_fee_bps, taker_fee_bps, max_slippage_bps, venue_id, investor_scope, status
    FROM markets WHERE id = p_old;
    UPDATE market_param_events SET market_id = p_new WHERE market_id = p_old;
    UPDATE circuit_breakers SET market_id = p_new WHERE market_id = p_old;
    UPDATE market_risk SET market_id = p_new WHERE market_id = p_old;
    DELETE FROM markets WHERE id = p_old;
END;
$$;

CREATE OR REPLACE FUNCTION market_draft_snapshot(p_market TEXT)
RETURNS JSONB
LANGUAGE sql
STABLE
SET search_path = public
AS $$
    SELECT to_jsonb(m) || jsonb_build_object(
        'param_events', COALESCE((SELECT jsonb_agg(to_jsonb(e) ORDER BY e.effective_at)
                                  FROM market_param_events e WHERE e.market_id = m.id), '[]'),
        'circuit_breakers', COALESCE((SELECT jsonb_agg(to_jsonb(e) ORDER BY e.effective_at)
                                      FROM circuit_breakers e WHERE e.market_id = m.id), '[]'),
        'market_risk', COALESCE((SELECT jsonb_agg(to_jsonb(e) ORDER BY e.effective_at)
                                 FROM market_risk e WHERE e.market_id = m.id), '[]')
    )
    FROM markets m WHERE m.id = p_market;
$$;

CREATE OR REPLACE FUNCTION market_draft_drop(p_market TEXT, p_actor_a UUID, p_actor_b UUID, p_reason TEXT)
RETURNS VOID
LANGUAGE plpgsql
SET search_path = public
AS $$
BEGIN
    INSERT INTO catalog_draft_events (venue_id, kind, key, action, before, actor_a, actor_b, reason)
    SELECT venue_id, 'market', id, 'remove', market_draft_snapshot(id), p_actor_a, p_actor_b, p_reason
    FROM markets WHERE id = p_market;
    DELETE FROM market_param_events WHERE market_id = p_market;
    DELETE FROM circuit_breakers WHERE market_id = p_market;
    DELETE FROM market_risk WHERE market_id = p_market;
    DELETE FROM markets WHERE id = p_market;
END;
$$;

-- A market on another venue in the same database needs that venue's staff.
CREATE OR REPLACE FUNCTION token_draft_lock(p_venue TEXT, p_ticker TEXT)
RETURNS tokens
LANGUAGE plpgsql
SET search_path = public
AS $$
DECLARE
    v_token tokens%ROWTYPE;
BEGIN
    SELECT * INTO v_token FROM tokens WHERE ticker = p_ticker FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    PERFORM 1 FROM markets WHERE base_ticker = p_ticker OR quote_ticker = p_ticker ORDER BY id FOR UPDATE;
    IF token_draft_blocker(p_ticker) IS NOT NULL
       OR EXISTS (SELECT 1 FROM markets
                  WHERE (base_ticker = p_ticker OR quote_ticker = p_ticker) AND venue_id <> p_venue) THEN
        RAISE EXCEPTION 'ASSET_IN_USE';
    END IF;
    RETURN v_token;
END;
$$;

CREATE OR REPLACE FUNCTION token_edit_ops(
    p_venue TEXT,
    p_ticker TEXT,
    p_new_ticker TEXT,
    p_decimals INT,
    p_name TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS TEXT
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_old tokens%ROWTYPE;
    v_new tokens%ROWTYPE;
    v_name TEXT := btrim(p_name);
    m markets%ROWTYPE;
    v_base TEXT;
    v_quote TEXT;
    v_id TEXT;
    v_before JSONB;
BEGIN
    PERFORM catalog_draft_gate(p_venue, p_actor_a, p_actor_b, p_reason);
    IF p_new_ticker IS NULL OR (p_new_ticker <> p_ticker AND p_new_ticker !~ '^[A-Z0-9]{2,16}$')
       OR p_decimals IS NULL OR p_decimals < 0 OR p_decimals > 18
       OR v_name IS NULL OR length(v_name) = 0 OR length(v_name) > 100 THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_old := token_draft_lock(p_venue, p_ticker);
    IF p_new_ticker = p_ticker THEN
        UPDATE tokens SET decimals = p_decimals, name = v_name WHERE ticker = p_ticker
        RETURNING * INTO v_new;
    ELSE
        IF EXISTS (SELECT 1 FROM tokens WHERE ticker = p_new_ticker)
           OR p_new_ticker = 'VND'
           OR EXISTS (SELECT 1 FROM venues WHERE quote_ticker = p_new_ticker) THEN
            RAISE EXCEPTION 'ASSET_EXISTS';
        END IF;
        INSERT INTO tokens (ticker, decimals, name) VALUES (p_new_ticker, p_decimals, v_name)
        RETURNING * INTO v_new;
        FOR m IN SELECT * FROM markets WHERE base_ticker = p_ticker OR quote_ticker = p_ticker ORDER BY id LOOP
            v_base := CASE WHEN m.base_ticker = p_ticker THEN p_new_ticker ELSE m.base_ticker END;
            v_quote := CASE WHEN m.quote_ticker = p_ticker THEN p_new_ticker ELSE m.quote_ticker END;
            v_id := v_base || '/' || v_quote;
            v_before := market_draft_snapshot(m.id);
            PERFORM market_draft_rekey(m.id, v_id, v_base, v_quote);
            INSERT INTO catalog_draft_events (venue_id, kind, key, action, before, after, actor_a, actor_b, reason)
            VALUES (p_venue, 'market', m.id, 'edit', v_before, market_draft_snapshot(v_id),
                    p_actor_a, p_actor_b, p_reason);
        END LOOP;
        DELETE FROM tokens WHERE ticker = p_ticker;
    END IF;
    INSERT INTO catalog_draft_events (venue_id, kind, key, action, before, after, actor_a, actor_b, reason)
    VALUES (p_venue, 'token', p_ticker, 'edit', to_jsonb(v_old), to_jsonb(v_new), p_actor_a, p_actor_b, p_reason);
    PERFORM audit_staff(p_actor_a, 'token_edit', jsonb_build_object(
        'ticker', p_ticker, 'new_ticker', p_new_ticker, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN p_new_ticker;
END;
$$;

-- Removes the token together with its draft markets.
CREATE OR REPLACE FUNCTION token_remove_ops(
    p_venue TEXT,
    p_ticker TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS TEXT
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_old tokens%ROWTYPE;
    v_market TEXT;
    v_markets TEXT[] := ARRAY[]::TEXT[];
BEGIN
    PERFORM catalog_draft_gate(p_venue, p_actor_a, p_actor_b, p_reason);
    v_old := token_draft_lock(p_venue, p_ticker);
    FOR v_market IN SELECT id FROM markets WHERE base_ticker = p_ticker OR quote_ticker = p_ticker ORDER BY id LOOP
        PERFORM market_draft_drop(v_market, p_actor_a, p_actor_b, p_reason);
        v_markets := v_markets || v_market;
    END LOOP;
    INSERT INTO catalog_draft_events (venue_id, kind, key, action, before, actor_a, actor_b, reason)
    VALUES (p_venue, 'token', p_ticker, 'remove', to_jsonb(v_old), p_actor_a, p_actor_b, p_reason);
    DELETE FROM tokens WHERE ticker = p_ticker;
    PERFORM audit_staff(p_actor_a, 'token_remove', jsonb_build_object(
        'ticker', p_ticker, 'markets', to_jsonb(v_markets), 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN p_ticker;
END;
$$;

CREATE OR REPLACE FUNCTION market_draft_lock(p_venue TEXT, p_market TEXT)
RETURNS markets
LANGUAGE plpgsql
SET search_path = public
AS $$
DECLARE
    v_market markets%ROWTYPE;
BEGIN
    SELECT * INTO v_market FROM markets WHERE id = p_market AND venue_id = p_venue FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    IF market_draft_blocker(p_market) IS NOT NULL THEN
        RAISE EXCEPTION 'MARKET_IN_USE';
    END IF;
    RETURN v_market;
END;
$$;

CREATE OR REPLACE FUNCTION market_edit_ops(
    p_venue TEXT,
    p_market TEXT,
    p_base TEXT,
    p_tick NUMERIC,
    p_lot NUMERIC,
    p_min NUMERIC,
    p_scope TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS TEXT
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_old markets%ROWTYPE;
    v_before JSONB;
    v_id TEXT := p_market;
BEGIN
    PERFORM catalog_draft_gate(p_venue, p_actor_a, p_actor_b, p_reason);
    IF p_tick IS NULL OR p_lot IS NULL OR p_min IS NULL
       OR p_tick <= 0 OR p_lot <= 0 OR p_min <= 0
       OR p_tick <> trunc(p_tick) OR p_lot <> trunc(p_lot) OR p_min <> trunc(p_min)
       OR p_scope IS NULL OR p_scope NOT IN ('any_verified', 'foreign_only')
       OR NOT EXISTS (SELECT 1 FROM tokens WHERE ticker = p_base) THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_old := market_draft_lock(p_venue, p_market);
    IF p_base = v_old.quote_ticker THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;
    v_before := market_draft_snapshot(p_market);
    IF p_base <> v_old.base_ticker THEN
        v_id := p_base || '/' || v_old.quote_ticker;
        PERFORM market_draft_rekey(p_market, v_id, p_base, v_old.quote_ticker);
    END IF;
    UPDATE markets
    SET tick_size = p_tick, lot_size = p_lot, min_size = p_min,
        investor_scope = p_scope::investor_scope
    WHERE id = v_id;
    -- The corrected values apply at once; earlier draft versions stay in the snapshot.
    DELETE FROM market_param_events WHERE market_id = v_id;
    INSERT INTO market_param_events (market_id, tick_size, lot_size, min_size, effective_at, actor_a, actor_b, reason)
    VALUES (v_id, p_tick, p_lot, p_min, CURRENT_TIMESTAMP, p_actor_a, p_actor_b, p_reason);
    INSERT INTO catalog_draft_events (venue_id, kind, key, action, before, after, actor_a, actor_b, reason)
    VALUES (p_venue, 'market', p_market, 'edit', v_before, market_draft_snapshot(v_id),
            p_actor_a, p_actor_b, p_reason);
    PERFORM audit_staff(p_actor_a, 'market_edit', jsonb_build_object(
        'market_id', p_market, 'new_market_id', v_id, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN v_id;
END;
$$;

CREATE OR REPLACE FUNCTION market_remove_ops(
    p_venue TEXT,
    p_market TEXT,
    p_actor_a UUID,
    p_actor_b UUID,
    p_reason TEXT
) RETURNS TEXT
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
BEGIN
    PERFORM catalog_draft_gate(p_venue, p_actor_a, p_actor_b, p_reason);
    PERFORM market_draft_lock(p_venue, p_market);
    PERFORM market_draft_drop(p_market, p_actor_a, p_actor_b, p_reason);
    PERFORM audit_staff(p_actor_a, 'market_remove', jsonb_build_object(
        'market_id', p_market, 'actor_b', p_actor_b, 'reason', p_reason
    ));
    RETURN p_market;
END;
$$;

-- `init_exchange` leaves alone every key staff edited or removed, and the key it became.
CREATE OR REPLACE FUNCTION catalog_staff_managed(p_kind TEXT, p_key TEXT)
RETURNS BOOLEAN
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public
AS $$
    SELECT EXISTS (
        SELECT 1 FROM catalog_draft_events
        WHERE kind = p_kind
          AND (key = p_key OR after->>(CASE WHEN p_kind = 'token' THEN 'ticker' ELSE 'id' END) = p_key)
    );
$$;

-- Internal helpers run only inside the functions above.
REVOKE ALL ON FUNCTION
    catalog_reference(REGCLASS, TEXT, TEXT[]),
    catalog_draft_gate(TEXT, UUID, UUID, TEXT),
    market_draft_rekey(TEXT, TEXT, TEXT, TEXT),
    market_draft_snapshot(TEXT),
    market_draft_drop(TEXT, UUID, UUID, TEXT),
    token_draft_lock(TEXT, TEXT),
    market_draft_lock(TEXT, TEXT)
    FROM PUBLIC;

DO $$
DECLARE
    v_role TEXT;
BEGIN
    FOREACH v_role IN ARRAY ARRAY['exchange_app', 'exchange_ops'] LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = v_role) THEN
            EXECUTE format('GRANT EXECUTE ON FUNCTION
                catalog_staff_managed(TEXT, TEXT),
                market_draft_blocker(TEXT),
                token_draft_blocker(TEXT),
                token_edit_ops(TEXT, TEXT, TEXT, INT, TEXT, UUID, UUID, TEXT),
                token_remove_ops(TEXT, TEXT, UUID, UUID, TEXT),
                market_edit_ops(TEXT, TEXT, TEXT, NUMERIC, NUMERIC, NUMERIC, TEXT, UUID, UUID, TEXT),
                market_remove_ops(TEXT, TEXT, UUID, UUID, TEXT)
                TO %I', v_role);
            EXECUTE format('GRANT SELECT ON catalog_draft_events TO %I', v_role);
            EXECUTE format('REVOKE INSERT, UPDATE, DELETE ON catalog_draft_events FROM %I', v_role);
        END IF;
    END LOOP;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping draft catalog grants';
END $$;
