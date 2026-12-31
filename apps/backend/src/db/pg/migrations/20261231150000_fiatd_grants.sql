-- fiatd also reads asset controls, pool claims, house deposit refs, and sweep requests.

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_fiat') THEN
        GRANT SELECT ON asset_controls, pool_positions, house_deposit_refs, sweep_requests TO exchange_fiat;
        GRANT UPDATE (status, tx_id) ON sweep_requests TO exchange_fiat;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping fiatd grants';
END $$;
