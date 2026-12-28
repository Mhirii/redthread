-- The phases without what a person moved. They belong to the last result, like its keys.
ALTER TABLE analyses ADD COLUMN guess jsonb;

-- The edges between the phases of a run that a person moved.
CREATE TABLE phase_edges (
    run_id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    -- With the guess that they were made for.
    moved jsonb NOT NULL,
    -- The files that counted then, with their settings. The edges only count while the run has the
    -- same ones.
    made_for jsonb NOT NULL,
    created_by uuid NOT NULL REFERENCES users,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);
