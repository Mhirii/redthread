-- What a Reconcile did, beside its batch on the board. One that only had something to say has no
-- batch.
CREATE TABLE reconciles (
    -- The same as of its batch.
    id uuid PRIMARY KEY,
    campaign_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    started_by uuid NOT NULL REFERENCES users,
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Whether its batch is in board_records.
    has_changes boolean NOT NULL,
    -- The suggestions in its batch.
    proposals uuid[] NOT NULL,
    -- What the new results showed, about cards that the person who started it sees.
    facts jsonb NOT NULL,
    -- What their AI was asked. Two can share one that nobody took yet.
    request_id uuid REFERENCES agent_requests ON DELETE SET NULL,
    -- The order they came in, which the time alone doesn't tell.
    number bigint GENERATED ALWAYS AS IDENTITY,
    FOREIGN KEY (campaign_id, workspace_id) REFERENCES campaigns (id, workspace_id) ON DELETE CASCADE
);
CREATE INDEX reconciles_campaign ON reconciles (campaign_id, number);
CREATE INDEX reconciles_request ON reconciles (request_id);

-- The result of each run that its board has, from "Put it on the board" or from Reconcile. A run whose
-- newest result has another version has something new.
CREATE TABLE board_runs (
    run_id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL,
    -- Of its analysis.
    version integer NOT NULL,
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);
