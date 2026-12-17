-- People can be disabled, not deleted: their records keep naming them. A
-- disabled user can't sign in by any method, and their sessions are ended.
ALTER TABLE users ADD COLUMN disabled_at timestamptz;
