-- no-transaction
-- Phase C step 1: add the custody ledger accounts, one value per migration.
-- PostgreSQL forbids ALTER TYPE ... ADD VALUE inside a transaction, and a file with several
-- statements runs as one implicit transaction. Schema that uses these values comes later.

ALTER TYPE ledger_account ADD VALUE IF NOT EXISTS 'suspense';
