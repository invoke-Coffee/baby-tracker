-- Iteration 3: children and diapers. Diapers carry every cross-cutting pattern
-- (client ids, updated_at conflicts, soft delete, history); later records copy them.

CREATE TYPE sex AS ENUM ('female', 'male');

CREATE TABLE children (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
  born_at timestamptz NOT NULL,
  gestational_age_days integer CHECK (gestational_age_days BETWEEN 154 AND 315),
  sex sex NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);

CREATE TYPE diaper_kind AS ENUM ('wet', 'dirty', 'both');

CREATE TABLE diapers (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),   -- usually client-generated
  child_id uuid NOT NULL REFERENCES children(id),
  at timestamptz NOT NULL,
  kind diaper_kind NOT NULL,
  -- 'pale' covers pale, white and clay stool: the app tells parents to call the doctor.
  color text CHECK (color IN ('black', 'green', 'yellow', 'brown', 'red', 'pale')),
  consistency text CHECK (consistency IN ('watery', 'seedy', 'soft', 'formed', 'hard')),
  note text CHECK (length(note) <= 1000),
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX diapers_child_at ON diapers (child_id, at DESC) WHERE deleted_at IS NULL;
CREATE INDEX diapers_deleted_at ON diapers (deleted_at) WHERE deleted_at IS NOT NULL;
