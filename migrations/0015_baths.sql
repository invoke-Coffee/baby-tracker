-- Baths: when, and an optional note. 0001's default privileges give baby_app
-- row access.
CREATE TABLE baths (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  bathed_at timestamptz NOT NULL,
  note text,
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);
CREATE INDEX baths_child ON baths (child_id, bathed_at DESC);
CREATE INDEX baths_deleted ON baths (deleted_at) WHERE deleted_at IS NOT NULL;
