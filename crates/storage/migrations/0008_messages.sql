-- What is said about the cards of a board. Rows are only ever added.
CREATE TABLE messages (
    id uuid PRIMARY KEY,
    campaign_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    -- A card can be gone from the board, or only be suggested, so nothing checks it here.
    node_id uuid NOT NULL,
    -- The person behind it.
    user_id uuid NOT NULL REFERENCES users,
    actor json NOT NULL,
    body text NOT NULL,
    at timestamptz NOT NULL,
    -- The order they came in, which the time alone doesn't tell.
    number bigint GENERATED ALWAYS AS IDENTITY,
    FOREIGN KEY (campaign_id, workspace_id) REFERENCES campaigns (id, workspace_id) ON DELETE CASCADE
);
CREATE INDEX messages_card ON messages (campaign_id, node_id, number);
