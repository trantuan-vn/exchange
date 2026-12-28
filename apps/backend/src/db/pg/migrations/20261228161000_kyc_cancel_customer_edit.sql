-- Cancel a customer edit that has not been resubmitted. The last approved
-- application stays in force and the account returns to approved.

CREATE OR REPLACE FUNCTION kyc_cancel_customer_edit(p_venue_id TEXT, p_account_id UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_account accounts%ROWTYPE;
    v_reason TEXT;
    v_decision TEXT;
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
    IF v_account.status <> 'draft' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    SELECT reason INTO v_reason
    FROM account_status_events
    WHERE account_id = p_account_id
    ORDER BY at DESC, id DESC
    LIMIT 1;
    IF v_reason IS DISTINCT FROM 'customer_edit' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    SELECT decision INTO v_decision
    FROM kyc_applications
    WHERE account_id = p_account_id
    ORDER BY submitted_at DESC
    LIMIT 1;
    IF v_decision IS DISTINCT FROM 'approved' THEN
        RAISE EXCEPTION 'INVALID_PARAMETER';
    END IF;

    UPDATE accounts SET status = 'approved' WHERE id = p_account_id;
    INSERT INTO account_status_events (account_id, status, actor_staff_id, reason)
    VALUES (p_account_id, 'approved', NULL, 'customer_edit_cancel');
END;
$$;

REVOKE ALL ON FUNCTION kyc_cancel_customer_edit(TEXT, UUID) FROM PUBLIC;

DO $$
BEGIN
    BEGIN
        GRANT EXECUTE ON FUNCTION kyc_cancel_customer_edit(TEXT, UUID) TO exchange_app;
    EXCEPTION
        WHEN undefined_object OR insufficient_privilege THEN
            RAISE NOTICE 'skipping exchange_app kyc_cancel_customer_edit grant';
    END;
END $$;
