-- Re-linking an account reseals the number with the current Transit key.
-- The application role may update only those columns on its own row.

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_app') THEN
        GRANT UPDATE (account_ciphertext, name_hmac, bank_code)
            ON client_bank_accounts TO exchange_app;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping client bank reseal grant';
END $$;
