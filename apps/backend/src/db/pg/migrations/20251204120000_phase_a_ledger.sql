-- no-transaction
-- Phase A: internal ledger, accounts, and the append-only command journal.
-- Not wrapped in a transaction: CREATE ROLE cannot run inside one.
-- PostgreSQL is the only order log. balances and users go away in this migration.

CREATE TABLE venues (
    id TEXT PRIMARY KEY,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

INSERT INTO venues (id) VALUES ('internal');

CREATE TABLE accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    signing_address TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, signing_address)
);

CREATE TYPE ledger_account AS ENUM (
    'client_available',
    'client_locked',
    'fee',
    'opening'
);

CREATE TABLE ledger_entries (
    id BIGSERIAL PRIMARY KEY,
    venue_id TEXT NOT NULL REFERENCES venues (id),
    tx_id UUID NOT NULL,
    account ledger_account NOT NULL,
    owner_account_id UUID REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    debit NUMERIC(39, 0) NOT NULL DEFAULT 0 CHECK (debit >= 0),
    credit NUMERIC(39, 0) NOT NULL DEFAULT 0 CHECK (credit >= 0),
    business_code TEXT NOT NULL,
    command_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK ((debit > 0) <> (credit > 0)),
    CHECK (
        (account IN ('client_available', 'client_locked') AND owner_account_id IS NOT NULL)
        OR (account IN ('fee', 'opening') AND owner_account_id IS NULL)
    )
);

CREATE INDEX ledger_entries_tx ON ledger_entries (tx_id);
CREATE INDEX ledger_entries_owner ON ledger_entries (owner_account_id, token_ticker);
CREATE INDEX ledger_entries_command ON ledger_entries (command_id);

CREATE OR REPLACE FUNCTION ledger_entries_balanced()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    bad INT;
BEGIN
    SELECT COUNT(*) INTO bad
    FROM (
        SELECT tx_id, token_ticker
        FROM ledger_entries
        WHERE tx_id = NEW.tx_id
        GROUP BY tx_id, token_ticker
        HAVING SUM(debit) <> SUM(credit)
    ) unbalanced;
    IF bad > 0 THEN
        RAISE EXCEPTION 'ledger unbalanced for tx %', NEW.tx_id;
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER ledger_entries_balanced
AFTER INSERT ON ledger_entries
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW
EXECUTE PROCEDURE ledger_entries_balanced();

CREATE TABLE balance_projections (
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    available NUMERIC(39, 0) NOT NULL CHECK (available >= 0),
    locked NUMERIC(39, 0) NOT NULL CHECK (locked >= 0),
    updated_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (account_id, token_ticker)
);

CREATE TABLE engine_events (
    seq BIGSERIAL PRIMARY KEY,
    command_id UUID NOT NULL,
    account_id UUID NOT NULL REFERENCES accounts (id),
    market_id TEXT REFERENCES markets (id),
    kind TEXT NOT NULL CHECK (kind IN ('place', 'cancel', 'cancel_all')),
    state TEXT NOT NULL CHECK (state IN ('received', 'committed', 'rejected')),
    request JSONB NOT NULL,
    result JSONB,
    ip TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (command_id, state)
);

CREATE INDEX engine_events_open ON engine_events (state, seq);

CREATE UNIQUE INDEX engine_events_terminal
    ON engine_events (command_id)
    WHERE state IN ('committed', 'rejected');

CREATE TABLE sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_hash BYTEA NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    expires_at TIMESTAMPTZ NOT NULL,
    ip TEXT,
    user_agent TEXT
);

CREATE TABLE auth_nonces (
    nonce TEXT PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE audit_log (
    id BIGSERIAL PRIMARY KEY,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    actor_account_id UUID REFERENCES accounts (id),
    action TEXT NOT NULL,
    ip TEXT,
    detail JSONB NOT NULL
);

ALTER TABLE markets
    ADD COLUMN max_slippage_bps INT NOT NULL DEFAULT 500
    CHECK (max_slippage_bps >= 0 AND max_slippage_bps <= 10000);

ALTER TABLE orders ADD COLUMN account_id UUID REFERENCES accounts (id);
ALTER TABLE orders ADD COLUMN command_id UUID;

ALTER TABLE trades ADD COLUMN buyer_account_id UUID REFERENCES accounts (id);
ALTER TABLE trades ADD COLUMN seller_account_id UUID REFERENCES accounts (id);
ALTER TABLE trades ADD COLUMN quote_amount NUMERIC(39, 0);
ALTER TABLE trades ADD COLUMN buyer_fee NUMERIC(39, 0);
ALTER TABLE trades ADD COLUMN seller_fee NUMERIC(39, 0);
ALTER TABLE trades ADD COLUMN maker_fee_bps_applied INT;
ALTER TABLE trades ADD COLUMN taker_fee_bps_applied INT;

-- Refuse to invent balances when open orders need more than open_interest.
DO $$
DECLARE
    mismatches TEXT;
BEGIN
    IF EXISTS (
        SELECT 1 FROM orders
        WHERE lower(user_address) = 'system'
          AND status IN ('pending', 'partially_filled')
    ) THEN
        RAISE EXCEPTION 'open orders belong to system';
    END IF;

    WITH open_orders AS (
        SELECT o.id,
               lower(o.user_address) AS address,
               o.side::text AS side,
               o.price,
               o.size,
               o.filled_size,
               m.base_ticker,
               m.quote_ticker,
               t.decimals AS base_decimals
        FROM orders o
        JOIN markets m ON m.id = o.market_id
        JOIN tokens t ON t.ticker = m.base_ticker
        WHERE o.status IN ('pending', 'partially_filled')
    ),
    buy_reserve AS (
        SELECT o.address,
               o.quote_ticker AS token,
               trunc(o.price * o.size / power(10::numeric, o.base_decimals), 0)
               - COALESCE((
                   SELECT SUM(trunc(o.price * tr.size / power(10::numeric, o.base_decimals), 0))
                   FROM trades tr
                   WHERE tr.buyer_order_id = o.id
               ), 0) AS reserve
        FROM open_orders o
        WHERE o.side = 'buy'
    ),
    sell_reserve AS (
        SELECT o.address,
               o.base_ticker AS token,
               (o.size - o.filled_size) AS reserve
        FROM open_orders o
        WHERE o.side = 'sell'
    ),
    needed AS (
        SELECT address, token, SUM(reserve) AS reserve
        FROM (
            SELECT address, token, reserve FROM buy_reserve
            UNION ALL
            SELECT address, token, reserve FROM sell_reserve
        ) s
        GROUP BY address, token
    ),
    bal AS (
        SELECT lower(user_address) AS address,
               token_ticker AS token,
               amount,
               open_interest
        FROM balances
        WHERE lower(user_address) <> 'system'
    ),
    bad AS (
        SELECT COALESCE(b.address, n.address) AS address,
               COALESCE(b.token, n.token) AS token
        FROM bal b
        FULL OUTER JOIN needed n ON n.address = b.address AND n.token = b.token
        WHERE COALESCE(b.open_interest, 0) <> COALESCE(n.reserve, 0)
           OR COALESCE(b.amount, 0) < COALESCE(b.open_interest, 0)
    )
    SELECT string_agg(format('(%s, %s)', address, token), ', ' ORDER BY address, token)
    INTO mismatches
    FROM bad;

    IF mismatches IS NOT NULL THEN
        RAISE EXCEPTION 'balance lock mismatch: %', mismatches;
    END IF;
END $$;

INSERT INTO accounts (venue_id, signing_address)
SELECT 'internal', lower(address)
FROM users
WHERE lower(address) <> 'system'
ON CONFLICT (venue_id, signing_address) DO NOTHING;

WITH src AS (
    SELECT a.id AS account_id,
           b.token_ticker,
           (b.amount - b.open_interest) AS available,
           b.open_interest AS locked,
           b.updated_at,
           gen_random_uuid() AS tx_id,
           gen_random_uuid() AS command_id
    FROM balances b
    JOIN accounts a
      ON a.venue_id = 'internal'
     AND a.signing_address = lower(b.user_address)
    WHERE lower(b.user_address) <> 'system'
),
lines AS (
    SELECT tx_id, NULL::uuid AS owner_account_id, token_ticker,
           available AS debit, 0::numeric AS credit, 'opening'::ledger_account AS account, command_id
    FROM src WHERE available > 0
    UNION ALL
    SELECT tx_id, account_id, token_ticker,
           0, available, 'client_available'::ledger_account, command_id
    FROM src WHERE available > 0
    UNION ALL
    SELECT tx_id, NULL::uuid, token_ticker,
           locked, 0, 'opening'::ledger_account, command_id
    FROM src WHERE locked > 0
    UNION ALL
    SELECT tx_id, account_id, token_ticker,
           0, locked, 'client_locked'::ledger_account, command_id
    FROM src WHERE locked > 0
)
INSERT INTO ledger_entries (
    venue_id, tx_id, account, owner_account_id, token_ticker, debit, credit, business_code, command_id
)
SELECT 'internal', tx_id, account, owner_account_id, token_ticker, debit, credit, 'opening', command_id
FROM lines;

INSERT INTO balance_projections (account_id, token_ticker, available, locked, updated_at)
SELECT a.id, b.token_ticker, b.amount - b.open_interest, b.open_interest, b.updated_at
FROM balances b
JOIN accounts a
  ON a.venue_id = 'internal'
 AND a.signing_address = lower(b.user_address)
WHERE lower(b.user_address) <> 'system';

WITH src AS (
    SELECT token_ticker, amount, gen_random_uuid() AS tx_id, gen_random_uuid() AS command_id
    FROM balances
    WHERE lower(user_address) = 'system' AND amount > 0
)
INSERT INTO ledger_entries (
    venue_id, tx_id, account, owner_account_id, token_ticker, debit, credit, business_code, command_id
)
SELECT 'internal', tx_id, 'opening'::ledger_account, NULL::uuid, token_ticker, amount, 0::numeric, 'opening', command_id
FROM src
UNION ALL
SELECT 'internal', tx_id, 'fee'::ledger_account, NULL::uuid, token_ticker, 0::numeric, amount, 'opening', command_id
FROM src;

UPDATE orders o
SET account_id = a.id,
    command_id = COALESCE(o.command_id, gen_random_uuid())
FROM accounts a
WHERE a.venue_id = 'internal'
  AND a.signing_address = lower(o.user_address);

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM orders WHERE account_id IS NULL OR command_id IS NULL) THEN
        RAISE EXCEPTION 'orders could not be attached to an account';
    END IF;
END $$;

ALTER TABLE orders ALTER COLUMN account_id SET NOT NULL;
ALTER TABLE orders ALTER COLUMN command_id SET NOT NULL;
ALTER TABLE orders DROP COLUMN user_address;
CREATE INDEX orders_account_status ON orders (account_id, status);

UPDATE trades tr
SET buyer_account_id = buyer.id,
    seller_account_id = seller.id,
    quote_amount = trunc(tr.price * tr.size / power(10::numeric, base.decimals), 0),
    maker_fee_bps_applied = m.maker_fee_bps,
    taker_fee_bps_applied = m.taker_fee_bps
FROM markets m
JOIN tokens base ON base.ticker = m.base_ticker
JOIN accounts buyer ON buyer.venue_id = 'internal'
JOIN accounts seller ON seller.venue_id = 'internal'
WHERE tr.market_id = m.id
  AND buyer.signing_address = lower(tr.buyer_address)
  AND seller.signing_address = lower(tr.seller_address);

UPDATE trades tr
SET buyer_fee = trunc(tr.size * (
        CASE WHEN tr.side = 'buy' THEN tr.taker_fee_bps_applied ELSE tr.maker_fee_bps_applied END
    ) / 10000, 0),
    seller_fee = trunc(tr.quote_amount * (
        CASE WHEN tr.side = 'sell' THEN tr.taker_fee_bps_applied ELSE tr.maker_fee_bps_applied END
    ) / 10000, 0)
WHERE tr.quote_amount IS NOT NULL;

DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM trades
        WHERE buyer_account_id IS NULL
           OR seller_account_id IS NULL
           OR quote_amount IS NULL
           OR buyer_fee IS NULL
           OR seller_fee IS NULL
           OR maker_fee_bps_applied IS NULL
           OR taker_fee_bps_applied IS NULL
    ) THEN
        RAISE EXCEPTION 'trades could not be attached to accounts';
    END IF;
END $$;

ALTER TABLE trades ALTER COLUMN buyer_account_id SET NOT NULL;
ALTER TABLE trades ALTER COLUMN seller_account_id SET NOT NULL;
ALTER TABLE trades ALTER COLUMN quote_amount SET NOT NULL;
ALTER TABLE trades ALTER COLUMN buyer_fee SET NOT NULL;
ALTER TABLE trades ALTER COLUMN seller_fee SET NOT NULL;
ALTER TABLE trades ALTER COLUMN maker_fee_bps_applied SET NOT NULL;
ALTER TABLE trades ALTER COLUMN taker_fee_bps_applied SET NOT NULL;

DO $$
DECLARE
    constraint_name TEXT;
BEGIN
    FOR constraint_name IN
        SELECT conname
        FROM pg_constraint
        WHERE conrelid = 'trades'::regclass
          AND contype = 'c'
          AND pg_get_constraintdef(oid) ILIKE '%buyer_address%'
    LOOP
        EXECUTE format('ALTER TABLE trades DROP CONSTRAINT %I', constraint_name);
    END LOOP;
END $$;

ALTER TABLE trades DROP COLUMN buyer_address;
ALTER TABLE trades DROP COLUMN seller_address;
ALTER TABLE trades ADD CONSTRAINT trades_no_self_trade CHECK (buyer_account_id <> seller_account_id);

DROP TABLE balances;
DROP TABLE users;

DO $$
BEGIN
    BEGIN
        CREATE ROLE exchange_app NOLOGIN;
    EXCEPTION
        WHEN duplicate_object THEN
            NULL;
        WHEN insufficient_privilege THEN
            RAISE NOTICE 'skipping exchange_app role creation';
            RETURN;
    END;

    GRANT SELECT, INSERT ON ledger_entries, engine_events, audit_log TO exchange_app;
    GRANT SELECT, INSERT, UPDATE ON balance_projections, orders, sessions TO exchange_app;
    GRANT DELETE ON sessions, auth_nonces TO exchange_app;
    GRANT SELECT, INSERT, UPDATE ON auth_nonces TO exchange_app;
    GRANT SELECT ON venues, tokens, markets TO exchange_app;
    GRANT SELECT, INSERT ON accounts, trades TO exchange_app;
    GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO exchange_app;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping exchange_app grants';
END $$;
