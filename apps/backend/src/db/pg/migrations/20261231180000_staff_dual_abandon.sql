-- Seat 2 failure must drop the waiting row so a corrected request can be seated.
-- The ops role updates the row while it is open and deletes it on abandon.

DO $$
DECLARE
    v_role TEXT;
BEGIN
    FOREACH v_role IN ARRAY ARRAY['exchange_app', 'exchange_ops'] LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = v_role) THEN
            EXECUTE format('GRANT DELETE ON staff_dual_requests TO %I', v_role);
        END IF;
    END LOOP;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping dual seat delete grants';
END $$;
