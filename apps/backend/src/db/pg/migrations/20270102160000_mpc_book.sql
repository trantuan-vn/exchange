-- Coordinator reads the staff book at signing time. It cannot write.
-- Not wrapped in a transaction: CREATE ROLE cannot run inside one.

DO $$
BEGIN
    BEGIN
        CREATE ROLE exchange_mpc NOLOGIN;
    EXCEPTION
        WHEN duplicate_object THEN NULL;
        WHEN insufficient_privilege THEN RAISE NOTICE 'skipping exchange_mpc role creation';
    END;
END $$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_mpc') THEN
        GRANT USAGE ON SCHEMA public TO exchange_mpc;
        GRANT SELECT ON asset_policies, asset_controls, address_screenings, custody_addresses
            TO exchange_mpc;
        GRANT exchange_mpc TO CURRENT_USER;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping exchange_mpc grants';
END $$;
