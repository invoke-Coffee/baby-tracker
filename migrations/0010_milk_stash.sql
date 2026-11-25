-- Iteration 11: the milk stash. The total is derived, never stored: finished
-- pumps add their amount, breast-milk bottles subtract the amount prepared, and
-- these manual adjustments (milk thrown out, a correction to what's really in
-- the freezer) add or subtract. Editing or deleting a pump or a bottle changes
-- the total with nothing to keep in step.

CREATE TABLE milk_stash_adjustments (     -- household record: no child_id
  id uuid PRIMARY KEY,
  at timestamptz NOT NULL,
  delta_ml integer NOT NULL CHECK (delta_ml <> 0 AND abs(delta_ml) <= 50000),
  reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 200),
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX milk_stash_adjustments_at ON milk_stash_adjustments (at DESC);
CREATE INDEX milk_stash_adjustments_deleted ON milk_stash_adjustments (deleted_at) WHERE deleted_at IS NOT NULL;
CREATE INDEX feeds_breast_milk_bottles ON feeds (started_at DESC)
  WHERE kind = 'bottle' AND milk_type = 'breast_milk' AND deleted_at IS NULL;
