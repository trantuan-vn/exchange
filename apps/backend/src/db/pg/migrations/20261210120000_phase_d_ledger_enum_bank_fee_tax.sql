-- no-transaction
-- Phase D: one ledger_account value per migration. Used by the next file.

ALTER TYPE ledger_account ADD VALUE IF NOT EXISTS 'bank_fee_tax';
