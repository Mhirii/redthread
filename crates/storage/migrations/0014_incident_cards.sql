-- Which incident a card was made for, so that no incident gets a second one. A row stays when its
-- card is removed.
CREATE TABLE incident_cards (
    campaign_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    node_id uuid NOT NULL,
    run_id uuid NOT NULL,
    -- The names from the thread group down to the request.
    path text[] NOT NULL,
    signal text NOT NULL CHECK (signal IN ('errors', 'sla', 'latency', 'throughput')),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    PRIMARY KEY (campaign_id, node_id),
    FOREIGN KEY (campaign_id, workspace_id) REFERENCES campaigns (id, workspace_id) ON DELETE CASCADE,
    FOREIGN KEY (run_id, workspace_id) REFERENCES runs (id, workspace_id) ON DELETE CASCADE
);
CREATE INDEX incident_cards_run ON incident_cards (run_id);
