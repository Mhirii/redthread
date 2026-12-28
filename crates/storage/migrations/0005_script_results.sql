-- Chosen by a person, when no script of the run includes all the others.
ALTER TABLE files ADD COLUMN main_script boolean NOT NULL DEFAULT false;
CREATE UNIQUE INDEX files_main_script ON files (run_id) WHERE main_script;

-- What the script and the results of a run say together. The answer itself is in S3.
CREATE TABLE script_results (
    run_id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    -- Grows whenever a file of the run changes. An answer for an older one is dropped.
    version integer NOT NULL DEFAULT 1,
    state text NOT NULL DEFAULT 'waiting'
        CHECK (state IN ('waiting', 'reading', 'read', 'refused', 'failed')),
    starts integer NOT NULL DEFAULT 0,
    -- Why there is no answer.
    refusal jsonb,
    -- The last answer, also while a newer one is worked out.
    object_key text,
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);
