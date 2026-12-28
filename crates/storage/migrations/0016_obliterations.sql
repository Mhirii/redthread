-- The line that stays of an obliterated project: its ID, who did it and when. It never holds a name
-- or anything else of the project, so nothing refers to `projects` here.
CREATE TABLE obliterations (
    project_id uuid PRIMARY KEY,
    asked_by uuid NOT NULL REFERENCES users,
    asked_at timestamptz NOT NULL DEFAULT now(),
    done_at timestamptz,
    -- How often it was started.
    starts integer NOT NULL DEFAULT 0,
    -- The last start left something behind. It is tried again.
    failed boolean NOT NULL DEFAULT false,
    -- How much was left then. Empty when nobody could tell.
    files_left bigint,
    rows_left bigint,
    CHECK (done_at IS NULL OR NOT failed),
    CHECK ((files_left IS NULL) = (rows_left IS NULL)),
    CHECK (failed OR files_left IS NULL)
);
CREATE INDEX obliterations_waiting ON obliterations (asked_at) WHERE done_at IS NULL;
