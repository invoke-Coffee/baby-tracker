-- Iteration 4: household settings, and the timer records: sleeps, feeds, pumps.
-- A running timer is a row with ended_at IS NULL; partial unique indexes allow
-- one per type per child (per user for pumps), so two phones starting at once
-- get one timer and one 409.

CREATE TABLE household_settings (
  id boolean PRIMARY KEY DEFAULT true CHECK (id),   -- single row
  time_zone text NOT NULL DEFAULT 'America/Toronto',
  night_start time NOT NULL DEFAULT '19:00',
  night_end time NOT NULL DEFAULT '07:00',
  units jsonb NOT NULL DEFAULT '{"weight": "kg", "length": "cm", "volume": "ml", "temperature": "c"}',
  side_suggestion text NOT NULL DEFAULT 'alternate_start'
    CHECK (side_suggestion IN ('alternate_start', 'last_ended')),
  timer_limits_minutes jsonb NOT NULL DEFAULT '{"feed": 90, "pump": 60, "nap": 360, "night": 840}',
  features jsonb NOT NULL DEFAULT '{"milk_stash": true, "medications": true, "milestones": false}',
  updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO household_settings DEFAULT VALUES;

CREATE TYPE sleep_kind AS ENUM ('nap', 'night');

CREATE TABLE sleeps (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  started_at timestamptz NOT NULL,
  ended_at timestamptz,
  kind sleep_kind NOT NULL,
  kind_overridden boolean NOT NULL DEFAULT false,   -- set by hand; re-tagging skips it
  note text CHECK (length(note) <= 1000),
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz,
  CHECK (ended_at IS NULL OR ended_at >= started_at)
);
CREATE UNIQUE INDEX one_running_sleep ON sleeps (child_id)
  WHERE ended_at IS NULL AND deleted_at IS NULL;
CREATE INDEX sleeps_child_started ON sleeps (child_id, started_at DESC) WHERE deleted_at IS NULL;
CREATE INDEX sleeps_deleted_at ON sleeps (deleted_at) WHERE deleted_at IS NOT NULL;

CREATE TYPE feed_kind AS ENUM ('breast', 'bottle');
CREATE TYPE milk_type AS ENUM ('breast_milk', 'formula');

-- Breast-feed side segments live in the row as JSON, [{side, started_at, ended_at}],
-- so a feed is one row for history, restore and the row lock that keeps at most
-- one segment open. (The design doc had a feed_segments table.)
CREATE TABLE feeds (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  kind feed_kind NOT NULL,
  started_at timestamptz NOT NULL,
  ended_at timestamptz,
  segments jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(segments) = 'array'),
  amount_ml integer,                    -- bottle only: prepared
  leftover_ml integer,                  -- bottle only: not drunk
  milk_type milk_type,                  -- bottle only
  note text CHECK (length(note) <= 1000),
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz,
  CHECK (
    (kind = 'breast' AND amount_ml IS NULL AND leftover_ml IS NULL AND milk_type IS NULL)
    OR (kind = 'bottle' AND amount_ml BETWEEN 1 AND 1000 AND milk_type IS NOT NULL
        AND ended_at IS NOT NULL AND segments = '[]'
        AND (leftover_ml IS NULL OR leftover_ml BETWEEN 0 AND amount_ml))
  ),
  CHECK (ended_at IS NULL OR ended_at >= started_at)
);
CREATE UNIQUE INDEX one_running_feed ON feeds (child_id)
  WHERE kind = 'breast' AND ended_at IS NULL AND deleted_at IS NULL;
CREATE INDEX feeds_child_started ON feeds (child_id, started_at DESC) WHERE deleted_at IS NULL;
CREATE INDEX feeds_deleted_at ON feeds (deleted_at) WHERE deleted_at IS NOT NULL;

-- Household record: no child. One running pump per person.
CREATE TABLE pumps (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  pumped_by uuid NOT NULL REFERENCES users(id),
  started_at timestamptz NOT NULL,
  ended_at timestamptz,
  left_ml integer CHECK (left_ml BETWEEN 0 AND 1000),
  right_ml integer CHECK (right_ml BETWEEN 0 AND 1000),
  total_ml integer CHECK (total_ml BETWEEN 0 AND 2000),   -- when the sides weren't measured apart
  note text CHECK (length(note) <= 1000),
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz,
  CHECK (total_ml IS NULL OR (left_ml IS NULL AND right_ml IS NULL)),
  CHECK (ended_at IS NULL OR ended_at >= started_at)
);
CREATE UNIQUE INDEX one_running_pump ON pumps (pumped_by)
  WHERE ended_at IS NULL AND deleted_at IS NULL;
CREATE INDEX pumps_started ON pumps (started_at DESC) WHERE deleted_at IS NULL;
CREATE INDEX pumps_deleted_at ON pumps (deleted_at) WHERE deleted_at IS NOT NULL;
