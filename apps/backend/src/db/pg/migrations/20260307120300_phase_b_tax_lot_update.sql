-- A vn_organization sale draws its open tax lots down in the trade transaction.
DO $$
BEGIN
    GRANT UPDATE (size_remaining, cost_remaining) ON tax_lots TO exchange_app;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping exchange_app tax_lots grant';
END $$;
