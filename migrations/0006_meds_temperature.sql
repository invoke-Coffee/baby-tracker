-- Iteration 7: medicines, doses and temperatures.

-- A child's medicines: configuration, archived rather than deleted.
CREATE TABLE medications (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  dose numeric(10, 3) NOT NULL CHECK (dose > 0),
  dose_unit text NOT NULL CHECK (length(dose_unit) BETWEEN 1 AND 20),   -- e.g. 'ml', 'drop', 'mg'
  min_gap_minutes integer CHECK (min_gap_minutes BETWEEN 1 AND 10080),
  max_per_day integer CHECK (max_per_day BETWEEN 1 AND 48),
  daily boolean NOT NULL DEFAULT false,   -- shows done / not done for today
  archived_at timestamptz,
  created_by uuid REFERENCES users(id),   -- null for the automatic vitamin D
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX medications_child ON medications (child_id) WHERE archived_at IS NULL;

CREATE TABLE medication_doses (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  medication_id uuid NOT NULL REFERENCES medications(id),
  given_at timestamptz NOT NULL,
  dose numeric(10, 3) NOT NULL CHECK (dose > 0),
  note text,
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX medication_doses_child ON medication_doses (child_id, given_at DESC);
CREATE INDEX medication_doses_med ON medication_doses (medication_id, given_at DESC) WHERE deleted_at IS NULL;
CREATE INDEX medication_doses_deleted ON medication_doses (deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TYPE temp_method AS ENUM ('rectal', 'armpit', 'ear', 'forehead');

-- Hundredths of a degree Celsius (the design said tenths): tenths of °C
-- can't hold every tenth of °F, so 98.7 °F would come back as 98.8.
CREATE TABLE temperatures (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  taken_at timestamptz NOT NULL,
  temp_cc integer NOT NULL CHECK (temp_cc BETWEEN 3000 AND 4500),
  method temp_method NOT NULL,
  note text,
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX temperatures_child ON temperatures (child_id, taken_at DESC);
CREATE INDEX temperatures_deleted ON temperatures (deleted_at) WHERE deleted_at IS NOT NULL;

-- Every child starts with vitamin D drops: daily, one drop, no limits. The
-- parents set the real dose; the app never suggests one.
CREATE FUNCTION add_vitamin_d() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO medications (child_id, name, dose, dose_unit, daily)
  VALUES (NEW.id, 'Vitamin D', 1, 'drop', true);
  RETURN NULL;
END $$;

CREATE TRIGGER children_vitamin_d
  AFTER INSERT ON children
  FOR EACH ROW EXECUTE FUNCTION add_vitamin_d();

INSERT INTO medications (child_id, name, dose, dose_unit, daily)
SELECT id, 'Vitamin D', 1, 'drop', true FROM children c
WHERE NOT EXISTS (SELECT 1 FROM medications m WHERE m.child_id = c.id);
