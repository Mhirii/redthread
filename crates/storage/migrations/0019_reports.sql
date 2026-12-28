-- What the report of a campaign keeps beside its paragraphs, which are on the board. A row is there
-- from the first time that someone writes the report, also after that is taken back.
CREATE TABLE reports (
    campaign_id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    -- The IANA name. All times in the sentences are in it, whoever updates them.
    timezone text NOT NULL,
    FOREIGN KEY (campaign_id, workspace_id) REFERENCES campaigns (id, workspace_id) ON DELETE CASCADE
);
