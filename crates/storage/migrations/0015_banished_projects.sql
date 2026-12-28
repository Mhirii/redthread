-- A banished project is hidden from everyone, and can be brought back until it is obliterated.
ALTER TABLE projects
    ADD COLUMN banished_at timestamptz,
    ADD COLUMN banished_by uuid REFERENCES users,
    -- Someone asked for it to be deleted for good. From then on, nobody can bring it back.
    ADD COLUMN obliterating boolean NOT NULL DEFAULT false,
    ADD CHECK ((banished_at IS NULL) = (banished_by IS NULL)),
    ADD CHECK (banished_at IS NOT NULL OR NOT obliterating);
CREATE INDEX projects_banished_at ON projects (banished_at) WHERE banished_at IS NOT NULL;
