-- Iteration 9: appointments (visit hubs), test types with readings, results.

CREATE TABLE appointments (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  visited_at timestamptz NOT NULL,
  provider text CHECK (length(provider) <= 200),
  reason text CHECK (length(reason) <= 200),
  notes text CHECK (length(notes) <= 10000),
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX appointments_child ON appointments (child_id, visited_at DESC);
CREATE INDEX appointments_deleted ON appointments (deleted_at) WHERE deleted_at IS NOT NULL;

ALTER TABLE measurements ADD COLUMN appointment_id uuid REFERENCES appointments(id);
CREATE INDEX measurements_appointment ON measurements (appointment_id) WHERE appointment_id IS NOT NULL;

CREATE TYPE result_kind AS ENUM ('number', 'pass_fail', 'score');

-- Shared across children. Seeded types come from data/tests.json; the seed
-- matches on `key` and only overwrites a row when the file's version is higher.
CREATE TABLE test_types (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  key text NOT NULL UNIQUE CHECK (key ~ '^[a-z0-9_]{1,50}$'),
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  description text CHECK (length(description) <= 1000),
  is_seeded boolean NOT NULL DEFAULT false,
  seed_version integer,
  archived_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE test_type_readings (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  test_type_id uuid NOT NULL REFERENCES test_types(id),
  key text NOT NULL CHECK (key ~ '^[a-z0-9_]{1,50}$'),
  label text NOT NULL CHECK (length(label) BETWEEN 1 AND 100),
  result_kind result_kind NOT NULL,
  unit text CHECK (length(unit) <= 20),
  normal_low numeric,
  normal_high numeric,
  options jsonb,                        -- {"methods": [...]} and/or {"max": n} for scores
  sort_order integer NOT NULL DEFAULT 0,
  UNIQUE (test_type_id, key),
  CHECK (normal_low IS NULL OR normal_high IS NULL OR normal_low <= normal_high)
);

CREATE TABLE test_results (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  test_type_id uuid NOT NULL REFERENCES test_types(id),
  taken_at timestamptz NOT NULL,
  method text CHECK (length(method) <= 50),
  appointment_id uuid REFERENCES appointments(id),
  note text,
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX test_results_child ON test_results (child_id, taken_at DESC);
CREATE INDEX test_results_type ON test_results (test_type_id, taken_at);
CREATE INDEX test_results_appointment ON test_results (appointment_id) WHERE appointment_id IS NOT NULL;
CREATE INDEX test_results_deleted ON test_results (deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TABLE test_result_values (
  test_result_id uuid NOT NULL REFERENCES test_results(id) ON DELETE CASCADE,
  reading_id uuid NOT NULL REFERENCES test_type_readings(id),
  numeric_value numeric,                -- number and score
  passed boolean,                       -- pass_fail
  PRIMARY KEY (test_result_id, reading_id),
  CHECK ((numeric_value IS NULL) <> (passed IS NULL))
);
