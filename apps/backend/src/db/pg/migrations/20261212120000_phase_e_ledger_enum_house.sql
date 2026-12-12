-- no-transaction
-- One value per file: several ADD VALUE statements share an implicit transaction.

ALTER TYPE ledger_account ADD VALUE IF NOT EXISTS 'house';
