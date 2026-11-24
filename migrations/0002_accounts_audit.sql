-- Iteration 2: accounts, sessions, login throttling, audit. Runs as the owner;
-- 0001's default privileges give baby_app row access to these tables.

CREATE TABLE users (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  username text NOT NULL UNIQUE CHECK (username ~ '^[a-z0-9._-]{1,64}$'),
  display_name text NOT NULL CHECK (length(display_name) BETWEEN 1 AND 100),
  email text UNIQUE,                    -- optional; used only to link an OIDC identity
  password_hash text,                   -- argon2id PHC string; null for OIDC-only users
  is_admin boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
  id text PRIMARY KEY,                  -- sha256 (hex) of the random cookie token
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at timestamptz NOT NULL DEFAULT now(),
  last_used_at timestamptz NOT NULL DEFAULT now(),
  expires_at timestamptz NOT NULL,      -- sliding: SESSION_DAYS after last use
  user_agent text,
  ip inet
);
CREATE INDEX sessions_user_id ON sessions (user_id);
CREATE INDEX sessions_expires_at ON sessions (expires_at);

-- Per-account failed-login counter, keyed by the attempted (lower-cased) name,
-- whether or not the account exists, so the delay doesn't reveal which do.
CREATE TABLE login_throttle (
  username text PRIMARY KEY,
  failures integer NOT NULL,
  last_failure_at timestamptz NOT NULL
);

CREATE TABLE audit_log (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  at timestamptz NOT NULL DEFAULT now(),
  user_id uuid REFERENCES users(id),
  ip inet,
  action text NOT NULL,                 -- login, login_failed, user_created, user_changed, ...
  details jsonb
);
CREATE INDEX audit_log_at ON audit_log (at);

CREATE TABLE record_history (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  at timestamptz NOT NULL DEFAULT now(),
  changed_by uuid NOT NULL REFERENCES users(id),
  table_name text NOT NULL,
  record_id uuid NOT NULL,
  operation text NOT NULL CHECK (operation IN ('update', 'delete', 'restore')),
  before jsonb NOT NULL,
  after jsonb
);
CREATE INDEX record_history_record ON record_history (table_name, record_id, at);

-- The app may add audit rows and read them, never rewrite or remove them.
REVOKE UPDATE, DELETE, TRUNCATE ON audit_log, record_history FROM baby_app;
