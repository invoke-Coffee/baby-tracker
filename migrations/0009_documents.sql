-- Iteration 10: documents (uploaded files or links) for a child, optionally
-- attached to a visit or a test result. Files live in UPLOAD_DIR under random
-- names; the database holds only the metadata.

CREATE TYPE document_kind AS ENUM ('pdf', 'image', 'link');

CREATE TABLE documents (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  title text NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  kind document_kind NOT NULL,
  -- For files: the stored name (a uuid plus extension), its type and size.
  file_name text CHECK (file_name ~ '^[0-9a-f-]{36}\.(pdf|jpg)$'),
  mime_type text,
  size_bytes bigint CHECK (size_bytes > 0),
  -- For links: an http(s) URL, never fetched by the server.
  url text CHECK (length(url) <= 2000 AND url ~* '^https?://'),
  -- Purging an old deleted visit or result unlinks its documents.
  appointment_id uuid REFERENCES appointments(id) ON DELETE SET NULL,
  test_result_id uuid REFERENCES test_results(id) ON DELETE SET NULL,
  -- When the document is dated (a lab report's date); defaults to the upload time.
  dated_at timestamptz NOT NULL DEFAULT now(),
  note text CHECK (length(note) <= 1000),
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz,
  CHECK ((kind = 'link') = (url IS NOT NULL)),
  CHECK ((kind = 'link') = (file_name IS NULL)),
  CHECK ((file_name IS NULL) = (mime_type IS NULL) AND (file_name IS NULL) = (size_bytes IS NULL))
);
CREATE INDEX documents_child ON documents (child_id, dated_at DESC);
CREATE INDEX documents_appointment ON documents (appointment_id) WHERE appointment_id IS NOT NULL;
CREATE INDEX documents_test_result ON documents (test_result_id) WHERE test_result_id IS NOT NULL;
CREATE INDEX documents_deleted ON documents (deleted_at) WHERE deleted_at IS NOT NULL;
