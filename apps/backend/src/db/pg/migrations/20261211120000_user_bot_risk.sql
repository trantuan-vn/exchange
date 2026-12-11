-- Bot 2: `user_bot` may appear on the command journal, and the app role may
-- store customer caps, read realized bot PnL, and flip the venue bot flag.

DO $$
DECLARE
    constraint_name TEXT;
BEGIN
    SELECT c.conname INTO constraint_name
    FROM pg_constraint c
    JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
    WHERE c.conrelid = 'engine_events'::regclass
      AND c.contype = 'c'
      AND a.attname = 'source'
    LIMIT 1;
    IF constraint_name IS NOT NULL THEN
        EXECUTE format('ALTER TABLE engine_events DROP CONSTRAINT %I', constraint_name);
    END IF;
END $$;

ALTER TABLE engine_events
    ADD CONSTRAINT engine_events_source_check
    CHECK (source IS NULL OR source IN ('ui', 'api', 'house_bot', 'user_bot'));

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT SELECT, INSERT, UPDATE ON account_risk_limits TO exchange_app;
        GRANT SELECT, INSERT ON user_bot_pnl TO exchange_app;
        GRANT SELECT ON venue_controls TO exchange_app;
        GRANT UPDATE (user_bots_enabled) ON venue_controls TO exchange_app;
        GRANT UPDATE (user_bots_enabled) ON venue_risk_caps TO exchange_app;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_ops') THEN
        GRANT UPDATE (user_bots_enabled) ON venue_controls TO exchange_ops;
        GRANT UPDATE (user_bots_enabled) ON venue_risk_caps TO exchange_ops;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping user bot risk grants';
END $$;
