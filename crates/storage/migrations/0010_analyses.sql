-- What the results of a run show. The rows and the result themselves are in S3.
CREATE TABLE analyses (
    run_id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    -- Grows whenever something the analysis depends on changes. A result for an older one is
    -- dropped. A row stays for as long as its run, so that no version comes twice.
    version integer NOT NULL DEFAULT 1,
    state text NOT NULL DEFAULT 'waiting'
        CHECK (state IN ('waiting', 'reading', 'read', 'refused', 'failed')),
    starts integer NOT NULL DEFAULT 0,
    -- These belong to the last result, also while a newer one is worked out.
    -- The version of our calculation.
    calculation integer,
    -- What the keys of its rows start with.
    rows_key text,
    object_key text,
    -- Every key that a start may have written to, and that wasn't deleted since.
    written text[] NOT NULL DEFAULT '{}',
    -- The last upload in parts that was started, so that the next start can end it. It costs
    -- nothing to end one that is finished.
    upload_key text,
    upload_id text,
    CHECK ((upload_key IS NULL) = (upload_id IS NULL)),
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);
