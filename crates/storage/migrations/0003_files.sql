ALTER TABLE runs ADD UNIQUE (id, workspace_id);

CREATE TABLE files (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    run_id uuid NOT NULL,
    name text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('jtl', 'jmx')),
    -- As announced. Every part is checked against it.
    size bigint NOT NULL CHECK (size > 0),
    -- The load generator it came from, when there are several.
    injector text,
    clock_offset_ms bigint NOT NULL DEFAULT 0,
    -- 'abandoned' waits for its data in S3 to be deleted. Nobody sees it any more.
    state text NOT NULL CHECK (state IN ('uploading', 'uploaded', 'abandoned')),
    object_key text NOT NULL,
    -- What S3 calls the upload while its parts arrive.
    upload_id text NOT NULL,
    created_by uuid NOT NULL REFERENCES users,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_part_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (id, workspace_id),
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);
CREATE INDEX files_run_id ON files (run_id);
CREATE INDEX files_unfinished ON files (last_part_at) WHERE state <> 'uploaded';

-- The parts that arrived, and those a server is sending to S3 right now. Here and not in memory,
-- so that any server can take the next one.
CREATE TABLE file_parts (
    file_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    number integer NOT NULL,
    -- S3 wants it back when the upload is finished. Empty while the part is being sent.
    tag text,
    claimed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (file_id, number),
    FOREIGN KEY (file_id, workspace_id) REFERENCES files (id, workspace_id) ON DELETE CASCADE
);
