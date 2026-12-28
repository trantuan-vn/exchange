-- Customer-initiated edit of an approved profile. The account returns to draft
-- so the existing submit path can open a new application. New orders stay closed
-- until staff approve the new application.

CREATE OR REPLACE FUNCTION kyc_reopen_for_edit(p_venue_id TEXT, p_account_id UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_account accounts%ROWTYPE;
BEGIN
    SELECT * INTO v_account
    FROM accounts
    WHERE id = p_account_id AND venue_id = p_venue_id
    FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'FORBIDDEN';
    END IF;
    IF v_account.status = 'in_review' THEN
        RAISE EXCEPTION 'APPLICATION_PENDING';
    END IF;
    IF v_account.status <> 'approved' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    UPDATE accounts SET status = 'draft' WHERE id = p_account_id;
    INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
    VALUES (p_account_id, 'draft', NULL, 'customer_edit');
END;
$$;

REVOKE ALL ON FUNCTION kyc_reopen_for_edit(TEXT, UUID) FROM PUBLIC;

DO $$
BEGIN
    BEGIN
        GRANT EXECUTE ON FUNCTION kyc_reopen_for_edit(TEXT, UUID) TO exchange_app;
    EXCEPTION
        WHEN undefined_object OR insufficient_privilege THEN
            RAISE NOTICE 'skipping exchange_app kyc_reopen_for_edit grant';
    END;
END $$;
