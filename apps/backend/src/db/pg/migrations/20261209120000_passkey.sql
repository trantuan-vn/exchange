-- Customer passkeys. The private key stays on the device. This table stores the
-- credential id and the P-256 public key (SEC1, 65 bytes, leading 0x04).

CREATE TABLE passkey_credentials (
    credential_id BYTEA PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    public_key BYTEA NOT NULL,
    sign_count BIGINT NOT NULL DEFAULT 0 CHECK (sign_count >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (octet_length(credential_id) BETWEEN 1 AND 1023),
    CHECK (octet_length(public_key) = 65),
    CHECK (get_byte(public_key, 0) = 4)
);

CREATE INDEX passkey_credentials_account ON passkey_credentials (account_id);

CREATE TABLE passkey_challenges (
    challenge_hash BYTEA PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('register', 'login')),
    user_handle BYTEA,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (octet_length(challenge_hash) = 32),
    CHECK (
        (kind = 'register' AND user_handle IS NOT NULL AND octet_length(user_handle) = 32)
        OR (kind = 'login' AND user_handle IS NULL)
    )
);
