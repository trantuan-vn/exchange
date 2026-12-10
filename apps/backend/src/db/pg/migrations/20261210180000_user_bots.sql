-- Khóa API của khách, trần rủi ro, bot grid/DCA và backtest.
-- Bot 1 chỉ ghi và chỉ đọc `api_keys` / `api_key_events`, và đọc trần tốc độ trên `venue_risk_caps`.

CREATE TABLE api_keys (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    label TEXT NOT NULL CHECK (char_length(label) BETWEEN 1 AND 64),
    key_id TEXT NOT NULL UNIQUE CHECK (key_id ~ '^exk_[0-9a-f]{16}$'),
    secret_ciphertext BYTEA NOT NULL,
    can_read BOOLEAN NOT NULL,
    can_trade BOOLEAN NOT NULL,
    ip_allowlist CIDR[] NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revoked_at TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    CHECK (can_read OR can_trade),
    CHECK (NOT can_trade OR cardinality(ip_allowlist) > 0)
);

CREATE INDEX api_keys_account ON api_keys (account_id, created_at);

CREATE OR REPLACE FUNCTION api_keys_secret_immutable()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF NEW.secret_ciphertext IS DISTINCT FROM OLD.secret_ciphertext THEN
        RAISE EXCEPTION 'API_KEY_SECRET_IMMUTABLE';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER api_keys_secret_immutable
BEFORE UPDATE ON api_keys
FOR EACH ROW
EXECUTE PROCEDURE api_keys_secret_immutable();

CREATE TABLE api_key_events (
    key_id TEXT NOT NULL REFERENCES api_keys (key_id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    ip INET,
    route TEXT NOT NULL,
    result TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE OR REPLACE FUNCTION api_key_events_append_only()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'API_KEY_EVENTS_IMMUTABLE';
END;
$$;

CREATE TRIGGER api_key_events_append_only
BEFORE UPDATE OR DELETE ON api_key_events
FOR EACH ROW
EXECUTE PROCEDURE api_key_events_append_only();

CREATE TABLE venue_risk_caps (
    venue_id TEXT PRIMARY KEY REFERENCES venues (id),
    max_order_quote NUMERIC(39, 0) NOT NULL,
    max_open_orders INT NOT NULL,
    max_orders_per_minute INT NOT NULL,
    max_daily_loss_quote NUMERIC(39, 0) NOT NULL,
    price_band_bps INT NOT NULL,
    api_read_per_10s INT NOT NULL,
    api_trade_per_10s INT NOT NULL,
    user_bots_enabled BOOLEAN NOT NULL DEFAULT FALSE
);

INSERT INTO venue_risk_caps (
    venue_id, max_order_quote, max_open_orders, max_orders_per_minute,
    max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s,
    user_bots_enabled
) VALUES
    ('internal', 100000000, 50, 30, 10000000, 500, 200, 100, FALSE),
    ('vn', 100000000, 50, 30, 10000000, 500, 200, 100, FALSE);

CREATE TABLE account_risk_limits (
    account_id UUID PRIMARY KEY REFERENCES accounts (id),
    max_order_quote NUMERIC(39, 0),
    max_open_orders INT,
    max_orders_per_minute INT,
    max_daily_loss_quote NUMERIC(39, 0),
    price_band_bps INT,
    api_read_per_10s INT,
    api_trade_per_10s INT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE user_bot_pnl (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    bot_id UUID,
    trade_id UUID NOT NULL UNIQUE,
    side TEXT NOT NULL CHECK (side IN ('buy', 'sell')),
    base_amount NUMERIC(39, 0) NOT NULL,
    quote_amount NUMERIC(39, 0) NOT NULL,
    fee_quote NUMERIC(39, 0) NOT NULL,
    tax_quote NUMERIC(39, 0) NOT NULL,
    closed_quote_pnl NUMERIC(39, 0) NOT NULL,
    at TIMESTAMPTZ NOT NULL
);

CREATE TABLE user_bots (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT NOT NULL REFERENCES markets (id),
    kind TEXT NOT NULL CHECK (kind IN ('grid', 'dca')),
    status TEXT NOT NULL CHECK (status IN ('draft', 'running', 'paused', 'halted', 'stopped')),
    config JSONB NOT NULL,
    max_quote_locked NUMERIC(39, 0),
    risk_ack_at TIMESTAMPTZ,
    generation INT NOT NULL DEFAULT 0,
    base_bought NUMERIC(39, 0) NOT NULL DEFAULT 0,
    base_sold NUMERIC(39, 0) NOT NULL DEFAULT 0,
    quote_spent NUMERIC(39, 0) NOT NULL DEFAULT 0,
    halt_reason TEXT CHECK (halt_reason IS NULL OR halt_reason IN ('daily_loss', 'venue')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

ALTER TABLE user_bot_pnl
    ADD CONSTRAINT user_bot_pnl_bot_fk
    FOREIGN KEY (bot_id) REFERENCES user_bots (id);

CREATE TABLE user_bot_levels (
    bot_id UUID NOT NULL REFERENCES user_bots (id),
    level_index INT NOT NULL,
    price NUMERIC(39, 0) NOT NULL,
    cycle INT NOT NULL DEFAULT 0,
    buy_status TEXT NOT NULL DEFAULT 'idle' CHECK (buy_status IN ('idle', 'open', 'filled')),
    sell_status TEXT NOT NULL DEFAULT 'idle' CHECK (sell_status IN ('idle', 'open', 'filled')),
    buy_command_id UUID,
    sell_command_id UUID,
    buy_order_id UUID,
    sell_order_id UUID,
    PRIMARY KEY (bot_id, level_index)
);

CREATE TABLE user_bot_slices (
    bot_id UUID NOT NULL REFERENCES user_bots (id),
    slice_index INT NOT NULL,
    due_at TIMESTAMPTZ NOT NULL,
    command_id UUID,
    order_id UUID,
    status TEXT NOT NULL CHECK (status IN ('scheduled', 'open', 'filled', 'expired')),
    PRIMARY KEY (bot_id, slice_index)
);

CREATE TABLE user_bot_events (
    bot_id UUID NOT NULL REFERENCES user_bots (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    kind TEXT NOT NULL CHECK (
        kind IN ('armed', 'paused', 'resumed', 'stopped', 'halted', 'placed', 'cancelled', 'filled')
    ),
    detail JSONB NOT NULL DEFAULT '{}'::jsonb
);

CREATE TABLE bot_backtests (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    request JSONB NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('running', 'done', 'failed')),
    result JSONB,
    error_code TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

ALTER TABLE venue_controls
    ADD COLUMN user_bots_enabled BOOLEAN NOT NULL DEFAULT FALSE;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT SELECT, INSERT ON api_keys TO exchange_app;
        GRANT UPDATE (revoked_at, last_used_at) ON api_keys TO exchange_app;
        GRANT INSERT ON api_key_events TO exchange_app;
        REVOKE UPDATE, DELETE ON api_key_events FROM exchange_app;
        GRANT SELECT ON venue_risk_caps TO exchange_app;
    END IF;
    REVOKE UPDATE, DELETE ON api_key_events FROM PUBLIC;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping api key grants';
END $$;
