-- Bot 3: the in-process scheduler reads and updates customer bots.
-- Events stay append-only.

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT SELECT, INSERT, UPDATE ON user_bots TO exchange_app;
        GRANT SELECT, INSERT, UPDATE ON user_bot_levels TO exchange_app;
        GRANT SELECT, INSERT, UPDATE ON user_bot_slices TO exchange_app;
        GRANT SELECT, INSERT ON user_bot_events TO exchange_app;
        REVOKE UPDATE, DELETE ON user_bot_events FROM exchange_app;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping user bot strategy grants';
END $$;
