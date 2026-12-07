-- no-transaction
-- Phase B step 1 of 2: add ledger_account value 'tax' alone.
-- PostgreSQL forbids ALTER TYPE ... ADD VALUE inside a transaction, and also
-- forbids using a newly added enum value in the same transaction that added it.
-- Schema that references 'tax' lives in the next migration.

ALTER TYPE ledger_account ADD VALUE IF NOT EXISTS 'tax';
