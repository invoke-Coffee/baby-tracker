-- Iteration 8: growth measurements. Weight in grams, length and head in
-- millimetres. `appointment_id` comes with appointments (iteration 9).

CREATE TYPE measurement_type AS ENUM ('weight_g', 'length_mm', 'head_mm');
CREATE TYPE measurement_source AS ENUM ('doctor', 'home');

CREATE TABLE measurements (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  measured_at timestamptz NOT NULL,
  type measurement_type NOT NULL,
  value integer NOT NULL CHECK (value > 0),
  source measurement_source NOT NULL,
  note text,
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz,
  CHECK (CASE type
    WHEN 'weight_g' THEN value BETWEEN 300 AND 40000
    WHEN 'length_mm' THEN value BETWEEN 200 AND 1300
    ELSE value BETWEEN 200 AND 600 END)
);
CREATE INDEX measurements_child ON measurements (child_id, measured_at DESC);
CREATE INDEX measurements_deleted ON measurements (deleted_at) WHERE deleted_at IS NOT NULL;
