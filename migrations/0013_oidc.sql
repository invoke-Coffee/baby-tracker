-- Iteration 12: OpenID Connect. An identity (issuer + subject) links to one
-- user; a user can have several. Users created by OIDC have no password
-- (users.password_hash was nullable from the start).

CREATE TABLE user_identities (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id      uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    issuer       text NOT NULL,
    subject      text NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 255),
    email        text,
    linked_at    timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    CONSTRAINT user_identities_subject UNIQUE (issuer, subject)
);
CREATE INDEX user_identities_user ON user_identities (user_id);
