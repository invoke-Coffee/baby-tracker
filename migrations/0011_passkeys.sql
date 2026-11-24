-- Iteration 13: passkeys. Each row is one credential, stored as webauthn-rs's
-- own `Passkey` (public key, algorithm, sign count, backup flags) in `passkey`
-- rather than in separate columns, so a library upgrade can't lose a field.
-- `credential_id` is kept apart and unique, to look the key up at sign-in.

CREATE TABLE passkeys (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id       uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    credential_id bytea NOT NULL CONSTRAINT passkeys_credential_id_key UNIQUE
                  CHECK (octet_length(credential_id) BETWEEN 16 AND 1023),
    passkey       jsonb NOT NULL,
    name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    created_at    timestamptz NOT NULL DEFAULT now(),
    last_used_at  timestamptz
);
CREATE INDEX passkeys_user ON passkeys (user_id);
