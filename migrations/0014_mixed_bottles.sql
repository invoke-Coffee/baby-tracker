-- A bottle can hold breast milk and formula together. Each bottle stores how
-- much of each was prepared; amount_ml stays as their total, and milk_type is
-- derived from the two: breast_milk, formula, or mixed. Leftovers are split
-- between the two in proportion (the milk is mixed in one bottle).

ALTER TABLE feeds
  ADD COLUMN breast_milk_ml integer,
  ADD COLUMN formula_ml integer;

UPDATE feeds SET
  breast_milk_ml = CASE WHEN milk_type = 'breast_milk' THEN amount_ml ELSE 0 END,
  formula_ml = CASE WHEN milk_type = 'formula' THEN amount_ml ELSE 0 END
WHERE kind = 'bottle';

DROP INDEX feeds_breast_milk_bottles;
ALTER TABLE feeds DROP CONSTRAINT feeds_check;
ALTER TABLE feeds DROP COLUMN milk_type;
DROP TYPE milk_type;
CREATE TYPE milk_type AS ENUM ('breast_milk', 'formula', 'mixed');

ALTER TABLE feeds ADD COLUMN milk_type milk_type GENERATED ALWAYS AS (
  CASE
    WHEN kind <> 'bottle' THEN NULL
    WHEN formula_ml = 0 THEN 'breast_milk'::milk_type
    WHEN breast_milk_ml = 0 THEN 'formula'::milk_type
    ELSE 'mixed'::milk_type
  END
) STORED;

ALTER TABLE feeds ADD CONSTRAINT feeds_bottle_check CHECK (
  (kind = 'breast' AND amount_ml IS NULL AND leftover_ml IS NULL
    AND breast_milk_ml IS NULL AND formula_ml IS NULL)
  OR (kind = 'bottle' AND breast_milk_ml >= 0 AND formula_ml >= 0
      AND amount_ml = breast_milk_ml + formula_ml AND amount_ml BETWEEN 1 AND 1000
      AND ended_at IS NOT NULL AND segments = '[]'
      AND (leftover_ml IS NULL OR leftover_ml BETWEEN 0 AND amount_ml))
);

-- The stash subtracts the breast milk in each bottle.
CREATE INDEX feeds_breast_milk_bottles ON feeds (started_at DESC)
  WHERE kind = 'bottle' AND breast_milk_ml > 0 AND deleted_at IS NULL;
