-- Scale S4: monthly archive in this database (same region, not a second primary).
-- Cold closed history leaves the hot tables. Open orders stay. Replica reads both.

CREATE SCHEMA archive;

CREATE TABLE archive.placement (
    id INT PRIMARY KEY CHECK (id = 1),
    database_name TEXT NOT NULL,
    region TEXT NOT NULL
);

CREATE TABLE archive.orders (
    LIKE public.orders INCLUDING DEFAULTS INCLUDING CONSTRAINTS
) PARTITION BY RANGE (created_at);
ALTER TABLE archive.orders ADD PRIMARY KEY (id, created_at);

CREATE TABLE archive.trades (
    LIKE public.trades INCLUDING DEFAULTS INCLUDING CONSTRAINTS
) PARTITION BY RANGE (timestamp);
ALTER TABLE archive.trades ADD PRIMARY KEY (id, timestamp);

CREATE TABLE archive.ledger_entries (
    LIKE public.ledger_entries INCLUDING DEFAULTS INCLUDING CONSTRAINTS
) PARTITION BY RANGE (created_at);
ALTER TABLE archive.ledger_entries ADD PRIMARY KEY (id, created_at);

CREATE TABLE archive.engine_events (
    LIKE public.engine_events INCLUDING DEFAULTS INCLUDING CONSTRAINTS
) PARTITION BY RANGE (created_at);
ALTER TABLE archive.engine_events ADD PRIMARY KEY (seq, created_at);

CREATE TABLE archive.statement_lines (
    LIKE public.statement_lines INCLUDING DEFAULTS INCLUDING CONSTRAINTS
);
ALTER TABLE archive.statement_lines ADD PRIMARY KEY (id);

CREATE TABLE archive.tax_withholdings (
    LIKE public.tax_withholdings INCLUDING DEFAULTS INCLUDING CONSTRAINTS
);
ALTER TABLE archive.tax_withholdings ADD PRIMARY KEY (id);

CREATE TABLE archive.tax_lots (
    LIKE public.tax_lots INCLUDING DEFAULTS INCLUDING CONSTRAINTS
);
ALTER TABLE archive.tax_lots ADD PRIMARY KEY (id);

CREATE TABLE archive.tax_lot_disposals (
    LIKE public.tax_lot_disposals INCLUDING DEFAULTS INCLUDING CONSTRAINTS
);
ALTER TABLE archive.tax_lot_disposals ADD PRIMARY KEY (id);

CREATE INDEX archive_orders_account ON archive.orders (account_id, created_at DESC);
CREATE INDEX archive_trades_buyer ON archive.trades (buyer_account_id, timestamp DESC);
CREATE INDEX archive_trades_seller ON archive.trades (seller_account_id, timestamp DESC);
CREATE INDEX archive_statements_account ON archive.statement_lines (account_id, created_at DESC);

CREATE TABLE ingest_cursor (
    venue_id TEXT PRIMARY KEY REFERENCES venues (id),
    last_timestamp TIMESTAMPTZ NOT NULL,
    last_id UUID NOT NULL
);

CREATE OR REPLACE FUNCTION archive.ensure_partition(parent text, at timestamptz)
RETURNS void
LANGUAGE plpgsql
AS $$
DECLARE
    start_ts timestamptz := date_trunc('month', at);
    end_ts timestamptz := start_ts + interval '1 month';
    child text := parent || '_' || to_char(start_ts, 'YYYYMM');
BEGIN
    EXECUTE format(
        'CREATE TABLE IF NOT EXISTS archive.%I PARTITION OF archive.%I FOR VALUES FROM (%L) TO (%L)',
        child,
        parent,
        start_ts,
        end_ts
    );
    EXECUTE format('GRANT SELECT ON archive.%I TO replica_reader', child);
END;
$$;

CREATE OR REPLACE FUNCTION archive.detach_cold(as_of timestamptz)
RETURNS bigint
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, archive
AS $$
DECLARE
    cutoff timestamptz := as_of - interval '90 days';
    new_region text;
    stored text;
    month timestamptz;
    moved bigint := 0;
    n bigint;
BEGIN
    PERFORM set_config('TimeZone', 'UTC', true);
    new_region := coalesce(
        (
            SELECT data_region
            FROM public.venues
            WHERE data_region IS NOT NULL AND data_region <> ''
            ORDER BY id
            LIMIT 1
        ),
        'local'
    );
    SELECT region INTO stored FROM archive.placement WHERE id = 1;
    IF stored IS NOT NULL AND stored IS DISTINCT FROM new_region THEN
        RAISE EXCEPTION 'REGION_MISMATCH';
    END IF;
    INSERT INTO archive.placement (id, database_name, region)
    VALUES (1, current_database(), new_region)
    ON CONFLICT (id) DO UPDATE
        SET database_name = EXCLUDED.database_name,
            region = EXCLUDED.region;

    LOCK TABLE public.orders, public.trades, public.ledger_entries, public.engine_events
        IN SHARE ROW EXCLUSIVE MODE;

    CREATE TEMP TABLE detach_trades (id UUID PRIMARY KEY) ON COMMIT DROP;
    INSERT INTO detach_trades (id)
    SELECT t.id
    FROM public.trades t
    WHERE t.timestamp < cutoff
      AND NOT EXISTS (
          SELECT 1
          FROM public.orders o
          WHERE o.id IN (t.buyer_order_id, t.seller_order_id)
            AND o.status IN ('pending', 'partially_filled')
      );

    DELETE FROM detach_trades d
    WHERE EXISTS (
        SELECT 1
        FROM public.tax_lots lot
        JOIN public.tax_lot_disposals disp ON disp.open_lot_id = lot.id
        WHERE lot.opened_by_trade_id = d.id
          AND NOT EXISTS (SELECT 1 FROM detach_trades other WHERE other.id = disp.trade_id)
    );

    INSERT INTO archive.tax_lot_disposals
    SELECT d.*
    FROM public.tax_lot_disposals d
    WHERE d.trade_id IN (SELECT id FROM detach_trades);
    DELETE FROM public.tax_lot_disposals d
    WHERE d.trade_id IN (SELECT id FROM detach_trades);

    INSERT INTO archive.tax_lots
    SELECT lot.*
    FROM public.tax_lots lot
    WHERE lot.opened_by_trade_id IN (SELECT id FROM detach_trades)
      AND NOT EXISTS (
          SELECT 1 FROM public.tax_lot_disposals disp WHERE disp.open_lot_id = lot.id
      );
    DELETE FROM public.tax_lots lot
    WHERE lot.opened_by_trade_id IN (SELECT id FROM detach_trades)
      AND NOT EXISTS (
          SELECT 1 FROM public.tax_lot_disposals disp WHERE disp.open_lot_id = lot.id
      );

    DELETE FROM detach_trades d
    WHERE EXISTS (
        SELECT 1 FROM public.tax_lots lot WHERE lot.opened_by_trade_id = d.id
    );

    INSERT INTO archive.tax_withholdings
    SELECT w.*
    FROM public.tax_withholdings w
    WHERE w.trade_id IN (SELECT id FROM detach_trades);
    DELETE FROM public.tax_withholdings w
    WHERE w.trade_id IN (SELECT id FROM detach_trades);

    INSERT INTO archive.statement_lines
    SELECT s.*
    FROM public.statement_lines s
    WHERE s.trade_id IN (SELECT id FROM detach_trades);
    DELETE FROM public.statement_lines s
    WHERE s.trade_id IN (SELECT id FROM detach_trades);

    CREATE TEMP TABLE detach_tx (tx_id UUID PRIMARY KEY) ON COMMIT DROP;
    INSERT INTO detach_tx (tx_id)
    SELECT DISTINCT l.tx_id
    FROM public.ledger_entries l
    WHERE (
        l.trade_id IN (SELECT id FROM detach_trades)
        OR (
            l.created_at < cutoff
            AND NOT EXISTS (
                SELECT 1
                FROM public.ledger_entries sibling
                WHERE sibling.tx_id = l.tx_id
                  AND sibling.created_at >= cutoff
            )
        )
    )
      AND NOT EXISTS (
          SELECT 1
          FROM public.ledger_entries sibling
          JOIN public.orders o ON o.command_id = sibling.command_id
          WHERE sibling.tx_id = l.tx_id
            AND o.status IN ('pending', 'partially_filled')
      );

    FOR month IN
        SELECT DISTINCT date_trunc('month', l.created_at)
        FROM public.ledger_entries l
        WHERE l.tx_id IN (SELECT tx_id FROM detach_tx)
    LOOP
        PERFORM archive.ensure_partition('ledger_entries', month);
    END LOOP;
    INSERT INTO archive.ledger_entries
    SELECT l.* FROM public.ledger_entries l
    WHERE l.tx_id IN (SELECT tx_id FROM detach_tx);
    DELETE FROM public.ledger_entries l
    WHERE l.tx_id IN (SELECT tx_id FROM detach_tx);
    GET DIAGNOSTICS n = ROW_COUNT;
    moved := moved + n;

    FOR month IN
        SELECT DISTINCT date_trunc('month', t.timestamp)
        FROM public.trades t
        WHERE t.id IN (SELECT id FROM detach_trades)
    LOOP
        PERFORM archive.ensure_partition('trades', month);
    END LOOP;
    INSERT INTO archive.trades
    SELECT t.* FROM public.trades t
    WHERE t.id IN (SELECT id FROM detach_trades);
    DELETE FROM public.trades t
    WHERE t.id IN (SELECT id FROM detach_trades);
    GET DIAGNOSTICS n = ROW_COUNT;
    moved := moved + n;

    CREATE TEMP TABLE detach_orders (id UUID PRIMARY KEY) ON COMMIT DROP;
    INSERT INTO detach_orders (id)
    SELECT o.id
    FROM public.orders o
    WHERE o.created_at < cutoff
      AND o.status NOT IN ('pending', 'partially_filled')
      AND NOT EXISTS (
          SELECT 1
          FROM public.trades t
          WHERE t.buyer_order_id = o.id OR t.seller_order_id = o.id
      );

    FOR month IN
        SELECT DISTINCT date_trunc('month', o.created_at)
        FROM public.orders o
        WHERE o.id IN (SELECT id FROM detach_orders)
    LOOP
        PERFORM archive.ensure_partition('orders', month);
    END LOOP;
    INSERT INTO archive.orders
    SELECT o.* FROM public.orders o
    WHERE o.id IN (SELECT id FROM detach_orders);
    DELETE FROM public.orders o
    WHERE o.id IN (SELECT id FROM detach_orders);
    GET DIAGNOSTICS n = ROW_COUNT;
    moved := moved + n;

    CREATE TEMP TABLE detach_events (seq bigint PRIMARY KEY) ON COMMIT DROP;
    INSERT INTO detach_events (seq)
    SELECT e.seq
    FROM public.engine_events e
    WHERE e.created_at < cutoff
      AND e.state IN ('committed', 'rejected')
      AND NOT EXISTS (
          SELECT 1
          FROM public.orders o
          WHERE o.command_id = e.command_id
            AND o.status IN ('pending', 'partially_filled')
      );

    FOR month IN
        SELECT DISTINCT date_trunc('month', e.created_at)
        FROM public.engine_events e
        WHERE e.seq IN (SELECT seq FROM detach_events)
    LOOP
        PERFORM archive.ensure_partition('engine_events', month);
    END LOOP;
    INSERT INTO archive.engine_events
    SELECT e.* FROM public.engine_events e
    WHERE e.seq IN (SELECT seq FROM detach_events);
    DELETE FROM public.engine_events e
    WHERE e.seq IN (SELECT seq FROM detach_events);
    GET DIAGNOSTICS n = ROW_COUNT;
    moved := moved + n;

    RETURN moved;
END;
$$;

CREATE OR REPLACE FUNCTION archive.drop_expired(as_of timestamptz)
RETURNS bigint
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, archive
AS $$
DECLARE
    parent text;
    child text;
    suffix text;
    month_end timestamptz;
    horizon timestamptz := as_of - interval '10 years';
    open_left boolean;
    dropped bigint := 0;
BEGIN
    PERFORM set_config('TimeZone', 'UTC', true);
    FOREACH parent IN ARRAY ARRAY['orders', 'trades', 'ledger_entries', 'engine_events']
    LOOP
        FOR child IN
            SELECT c.relname
            FROM pg_inherits i
            JOIN pg_class c ON c.oid = i.inhrelid
            JOIN pg_class p ON p.oid = i.inhparent
            JOIN pg_namespace n ON n.oid = p.relnamespace
            WHERE n.nspname = 'archive' AND p.relname = parent
        LOOP
            suffix := substring(child FROM char_length(parent) + 2);
            IF suffix !~ '^[0-9]{6}$' THEN
                CONTINUE;
            END IF;
            month_end := to_timestamp(suffix || '01', 'YYYYMMDD') + interval '1 month';
            IF month_end > horizon THEN
                CONTINUE;
            END IF;
            IF parent = 'orders' THEN
                EXECUTE format(
                    'SELECT EXISTS (SELECT 1 FROM archive.%I WHERE status IN (''pending'', ''partially_filled''))',
                    child
                ) INTO open_left;
                IF open_left THEN
                    CONTINUE;
                END IF;
            END IF;
            EXECUTE format('DROP TABLE archive.%I', child);
            dropped := dropped + 1;
        END LOOP;
    END LOOP;
    DELETE FROM archive.statement_lines WHERE created_at < horizon;
    DELETE FROM archive.tax_withholdings WHERE created_at < horizon;
    DELETE FROM archive.tax_lots WHERE created_at < horizon;
    RETURN dropped;
END;
$$;

REVOKE ALL ON FUNCTION archive.ensure_partition(text, timestamptz) FROM PUBLIC;
REVOKE ALL ON FUNCTION archive.detach_cold(timestamptz) FROM PUBLIC;
REVOKE ALL ON FUNCTION archive.drop_expired(timestamptz) FROM PUBLIC;
REVOKE ALL ON SCHEMA archive FROM PUBLIC;
