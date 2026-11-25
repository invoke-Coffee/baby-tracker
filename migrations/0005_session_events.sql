-- Tell live-update streams when sessions end (sign-out, revoke, password
-- change, user removed, expiry purge), so a stream on a dead session closes.
-- Statement-level: one notification per DELETE, however many rows.
CREATE FUNCTION notify_sessions_changed() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  PERFORM pg_notify('changes', '{"type":"sessions.changed"}');
  RETURN NULL;
END $$;

CREATE TRIGGER sessions_changed
  AFTER DELETE ON sessions
  FOR EACH STATEMENT EXECUTE FUNCTION notify_sessions_changed();
