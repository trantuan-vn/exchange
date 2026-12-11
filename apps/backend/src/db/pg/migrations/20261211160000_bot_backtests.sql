-- Bot 4: the app role reads and writes backtest rows. The table itself landed with bot 1.

CREATE INDEX IF NOT EXISTS bot_backtests_running
    ON bot_backtests (created_at)
    WHERE status = 'running';

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT SELECT, INSERT, UPDATE ON bot_backtests TO exchange_app;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping backtest grants';
END $$;
