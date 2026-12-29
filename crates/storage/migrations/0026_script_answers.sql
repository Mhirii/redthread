-- What someone said about a script of a project whose code doesn't show what it reads and sets.
CREATE TABLE script_answers (
    project_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    -- Of the whole script, so the answer holds in every run that has it.
    content_hash text NOT NULL,
    reads text[] NOT NULL,
    sets text[] NOT NULL,
    created_by uuid NOT NULL REFERENCES users,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project_id, content_hash),
    FOREIGN KEY (project_id, workspace_id) REFERENCES projects (id, workspace_id) ON DELETE CASCADE
);
