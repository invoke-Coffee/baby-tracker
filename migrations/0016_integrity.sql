-- Checks the database makes for every route, found missing by a QA pass.

-- 1. Emails are unique whatever their case: sign-in looks them up with lower().
-- Same name as the old constraint, so the 409 mapping stays as it is.
ALTER TABLE users DROP CONSTRAINT users_email_key;
CREATE UNIQUE INDEX users_email_key ON users (lower(email));

-- 2. A child's records can't predate the birth (five minutes' grace for
-- clocks). Raised as SQLSTATE BT001 with the column, which the app turns into
-- a 422 on that field. Rows already earlier keep working until the time moves.
CREATE FUNCTION not_before_birth() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
  t timestamptz := (to_jsonb(NEW) ->> TG_ARGV[0])::timestamptz;
BEGIN
  IF TG_OP = 'UPDATE' AND t IS NOT DISTINCT FROM (to_jsonb(OLD) ->> TG_ARGV[0])::timestamptz THEN
    RETURN NEW;
  END IF;
  IF t < (SELECT born_at FROM children WHERE id = NEW.child_id) - interval '5 minutes' THEN
    RAISE EXCEPTION 'before the birth' USING ERRCODE = 'BT001', COLUMN = TG_ARGV[0];
  END IF;
  RETURN NEW;
END $$;

CREATE TRIGGER diapers_after_birth BEFORE INSERT OR UPDATE ON diapers
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('at');
CREATE TRIGGER feeds_after_birth BEFORE INSERT OR UPDATE ON feeds
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('started_at');
CREATE TRIGGER sleeps_after_birth BEFORE INSERT OR UPDATE ON sleeps
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('started_at');
CREATE TRIGGER baths_after_birth BEFORE INSERT OR UPDATE ON baths
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('bathed_at');
CREATE TRIGGER temperatures_after_birth BEFORE INSERT OR UPDATE ON temperatures
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('taken_at');
CREATE TRIGGER medication_doses_after_birth BEFORE INSERT OR UPDATE ON medication_doses
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('given_at');
CREATE TRIGGER measurements_after_birth BEFORE INSERT OR UPDATE ON measurements
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('measured_at');
CREATE TRIGGER test_results_after_birth BEFORE INSERT OR UPDATE ON test_results
  FOR EACH ROW EXECUTE FUNCTION not_before_birth('taken_at');

-- 3. A record id belongs to one kind of record: the timeline pages on
-- (time, id) across all of them. Retries into the same table still reach its
-- own ON CONFLICT; another table's id raises BT002, answered as id_conflict.
CREATE TABLE record_ids (
  id uuid PRIMARY KEY,
  tbl text NOT NULL
);
INSERT INTO record_ids
  SELECT id, 'diapers' FROM diapers
  UNION ALL SELECT id, 'feeds' FROM feeds
  UNION ALL SELECT id, 'sleeps' FROM sleeps
  UNION ALL SELECT id, 'pumps' FROM pumps
  UNION ALL SELECT id, 'baths' FROM baths
  UNION ALL SELECT id, 'temperatures' FROM temperatures
  UNION ALL SELECT id, 'medication_doses' FROM medication_doses
  UNION ALL SELECT id, 'measurements' FROM measurements
  UNION ALL SELECT id, 'test_results' FROM test_results
  UNION ALL SELECT id, 'appointments' FROM appointments
  UNION ALL SELECT id, 'documents' FROM documents
  UNION ALL SELECT id, 'milk_stash_adjustments' FROM milk_stash_adjustments
ON CONFLICT (id) DO NOTHING;

CREATE FUNCTION claim_record_id() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO record_ids (id, tbl) VALUES (NEW.id, TG_TABLE_NAME) ON CONFLICT (id) DO NOTHING;
  IF NOT EXISTS (SELECT 1 FROM record_ids WHERE id = NEW.id AND tbl = TG_TABLE_NAME) THEN
    RAISE EXCEPTION 'id used by another kind of record' USING ERRCODE = 'BT002';
  END IF;
  RETURN NEW;
END $$;

CREATE TRIGGER diapers_id BEFORE INSERT ON diapers FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER feeds_id BEFORE INSERT ON feeds FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER sleeps_id BEFORE INSERT ON sleeps FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER pumps_id BEFORE INSERT ON pumps FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER baths_id BEFORE INSERT ON baths FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER temperatures_id BEFORE INSERT ON temperatures FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER medication_doses_id BEFORE INSERT ON medication_doses FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER measurements_id BEFORE INSERT ON measurements FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER test_results_id BEFORE INSERT ON test_results FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER appointments_id BEFORE INSERT ON appointments FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER documents_id BEFORE INSERT ON documents FOR EACH ROW EXECUTE FUNCTION claim_record_id();
CREATE TRIGGER milk_stash_adjustments_id BEFORE INSERT ON milk_stash_adjustments FOR EACH ROW EXECUTE FUNCTION claim_record_id();

-- 4. CSV cells a spreadsheet would run as a formula get a leading quote.
-- Negative numbers stay numbers.
CREATE FUNCTION csv_safe(v text) RETURNS text LANGUAGE sql IMMUTABLE AS $$
  SELECT CASE
    WHEN v ~ '^[=+@\t\r]' OR (v ~ '^-' AND v !~ '^-[0-9]+(\.[0-9]+)?$') THEN '''' || v
    ELSE v
  END
$$;
