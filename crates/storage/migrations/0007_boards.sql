-- The board of a campaign as it is now, so that loading never replays everything. A campaign
-- without a row has an empty board. `json` keeps the text as it was written, which `jsonb` doesn't.
CREATE TABLE boards (
    campaign_id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    -- Of the newest record.
    seq bigint NOT NULL,
    -- One that an older version wrote is replayed from the records.
    format integer NOT NULL,
    board json NOT NULL,
    FOREIGN KEY (campaign_id, workspace_id) REFERENCES campaigns (id, workspace_id) ON DELETE CASCADE
);

-- Every change ever made to a board. Rows are only ever added.
CREATE TABLE board_records (
    campaign_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    seq bigint NOT NULL,
    -- One action, undone in one step.
    batch_id uuid NOT NULL,
    -- The person behind it. Empty for an algorithm that nobody started.
    user_id uuid REFERENCES users,
    record json NOT NULL,
    PRIMARY KEY (campaign_id, seq),
    FOREIGN KEY (campaign_id, workspace_id) REFERENCES campaigns (id, workspace_id) ON DELETE CASCADE
);
CREATE INDEX board_records_batch ON board_records (campaign_id, batch_id);
CREATE INDEX board_records_user ON board_records (campaign_id, user_id);
