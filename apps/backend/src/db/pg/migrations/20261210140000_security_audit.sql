-- Bảo mật 6. Append-only security audit. Application roles insert and select.
-- UPDATE is refused. DELETE is refused unless security_audit_erase is in the
-- same transaction, and that function is granted only to exchange_audit_erase.
-- Workload binaries do not use that role. One operator is not enough.

CREATE TABLE security_audit (
    id BIGSERIAL PRIMARY KEY,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    source TEXT NOT NULL CHECK (source IN ('vault', 'kms', 'hsm', 'mpc', 'approval')),
    action TEXT NOT NULL,
    subject TEXT NOT NULL,
    result TEXT NOT NULL,
    detail JSONB NOT NULL DEFAULT '{}'::jsonb
);

CREATE OR REPLACE FUNCTION security_audit_redact()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF lower(NEW.action || ' ' || NEW.subject || ' ' || NEW.result || ' ' || NEW.detail::text)
        ~ '(turnkey|password|begin private|hvs\.|sk-|mnemonic|share=|fireblocks|dfns|bitgo|cobo|copper|private_key|key_share)'
    THEN
        RAISE EXCEPTION 'SECURITY_AUDIT_REJECTED';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER security_audit_redact
BEFORE INSERT ON security_audit
FOR EACH ROW
EXECUTE PROCEDURE security_audit_redact();

CREATE OR REPLACE FUNCTION security_audit_immutable()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'SECURITY_AUDIT_IMMUTABLE';
    END IF;
    IF TG_OP = 'DELETE' AND current_setting('assurance.dual_erase', true) IS DISTINCT FROM '1' THEN
        RAISE EXCEPTION 'SECURITY_AUDIT_IMMUTABLE';
    END IF;
    RETURN OLD;
END;
$$;

CREATE TRIGGER security_audit_immutable
BEFORE UPDATE OR DELETE ON security_audit
FOR EACH ROW
EXECUTE PROCEDURE security_audit_immutable();

CREATE OR REPLACE FUNCTION security_audit_erase(p_id BIGINT, p_a UUID, p_b UUID)
RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public
AS $$
DECLARE
    v_action TEXT;
BEGIN
    IF p_a IS NULL OR p_b IS NULL OR p_a = p_b THEN
        RAISE EXCEPTION 'SECURITY_AUDIT_DUAL_CONTROL';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM staff_members WHERE id = p_a AND disabled_at IS NULL
    ) OR NOT EXISTS (
        SELECT 1 FROM staff_members WHERE id = p_b AND disabled_at IS NULL
    ) THEN
        RAISE EXCEPTION 'SECURITY_AUDIT_DUAL_CONTROL';
    END IF;
    SELECT action INTO v_action FROM security_audit WHERE id = p_id;
    IF NOT FOUND OR v_action = 'audit_erasure' THEN
        RAISE EXCEPTION 'SECURITY_AUDIT_DUAL_CONTROL';
    END IF;
    INSERT INTO security_audit (source, action, subject, result, detail)
    VALUES (
        'approval',
        'audit_erasure',
        p_id::text,
        'ok',
        jsonb_build_object('operator_a', p_a::text, 'operator_b', p_b::text)
    );
    PERFORM set_config('assurance.dual_erase', '1', true);
    DELETE FROM security_audit WHERE id = p_id;
END;
$$;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_audit_erase') THEN
        CREATE ROLE exchange_audit_erase NOLOGIN;
    END IF;
EXCEPTION
    WHEN insufficient_privilege THEN
        RAISE NOTICE 'skipping exchange_audit_erase role';
END $$;

DO $$
DECLARE
    role_name TEXT;
BEGIN
    FOREACH role_name IN ARRAY ARRAY[
        'exchange_app', 'exchange_ops', 'exchange_signer', 'exchange_custody', 'exchange_fiat'
    ]
    LOOP
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = role_name) THEN
            EXECUTE format('GRANT SELECT, INSERT ON security_audit TO %I', role_name);
            EXECUTE format('GRANT USAGE, SELECT ON SEQUENCE security_audit_id_seq TO %I', role_name);
            EXECUTE format('REVOKE UPDATE, DELETE ON security_audit FROM %I', role_name);
            EXECUTE format(
                'REVOKE ALL ON FUNCTION security_audit_erase(BIGINT, UUID, UUID) FROM %I',
                role_name
            );
        END IF;
    END LOOP;
    REVOKE UPDATE, DELETE ON security_audit FROM PUBLIC;
    REVOKE ALL ON FUNCTION security_audit_erase(BIGINT, UUID, UUID) FROM PUBLIC;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'exchange_audit_erase') THEN
        GRANT EXECUTE ON FUNCTION security_audit_erase(BIGINT, UUID, UUID) TO exchange_audit_erase;
    END IF;
EXCEPTION
    WHEN undefined_object OR insufficient_privilege THEN
        RAISE NOTICE 'skipping security audit grants';
END $$;
