-- no-transaction
-- Phase C step 1: one ledger_account value per migration (see 20260308120000).

ALTER TYPE ledger_account ADD VALUE IF NOT EXISTS 'withdrawal_broadcast';
