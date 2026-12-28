-- What people said about the script of a run, where the app only guessed or found nothing.
-- The element and the dependency are in the script, which is a file in S3.
CREATE TABLE label_choices (
    run_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    -- As it is listed, without credentials.
    label text NOT NULL,
    element_id uuid NOT NULL,
    created_by uuid NOT NULL REFERENCES users,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (run_id, label),
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);

CREATE TABLE dependency_answers (
    run_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    dependency_id uuid NOT NULL,
    holds boolean NOT NULL,
    created_by uuid NOT NULL REFERENCES users,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (run_id, dependency_id),
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);
