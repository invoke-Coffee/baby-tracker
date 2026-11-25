-- Iteration 14: developmental milestones. The reference list (CDC checklists)
-- is seeded from data/milestones.json at start, matched on `key`. An item
-- dropped from the file is marked retired, not deleted, so marks on it stay.

CREATE TYPE milestone_category AS ENUM ('social', 'language', 'cognitive', 'movement');

CREATE TABLE milestones (
    id                 uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    key                text NOT NULL UNIQUE,
    category           milestone_category NOT NULL,
    description        text NOT NULL,
    typical_age_months integer NOT NULL CHECK (typical_age_months BETWEEN 1 AND 72),
    sort               integer NOT NULL,
    source             text,
    retired            boolean NOT NULL DEFAULT false
);

-- A mark: the child reached it on that day. Removing a mark deletes the row;
-- record_history keeps what it was.
CREATE TABLE child_milestones (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    child_id     uuid NOT NULL REFERENCES children(id),
    milestone_id uuid NOT NULL REFERENCES milestones(id),
    achieved_on  date NOT NULL,
    note         text CHECK (note IS NULL OR char_length(note) BETWEEN 1 AND 1000),
    created_by   uuid NOT NULL REFERENCES users(id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT child_milestones_once UNIQUE (child_id, milestone_id)
);
