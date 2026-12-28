-- What people ask of their AI. Only the person who asked ever gets to see it.
CREATE SEQUENCE request_claim_numbers;
CREATE TABLE agent_requests (
    id uuid PRIMARY KEY,
    campaign_id uuid NOT NULL,
    workspace_id uuid NOT NULL,
    requested_by uuid NOT NULL REFERENCES users,
    kind text NOT NULL CHECK (kind IN ('ask', 'reverify', 'reconcile')),
    -- The card it is about, or empty for the whole board. A card can be gone, so nothing checks it.
    node_id uuid,
    prompt text NOT NULL,
    status text NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'claimed', 'done', 'failed', 'stopped')),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Of the newest claim. Every older one is refused.
    claim bigint UNIQUE,
    started_at timestamptz,
    -- The last call with the claim.
    heard_at timestamptz,
    -- What the AI did, and last what it does now.
    steps text[] NOT NULL DEFAULT '{}',
    -- What it found, or why it failed.
    result text,
    -- The suggestions it made for this.
    proposals uuid[] NOT NULL DEFAULT '{}',
    -- Grows with everything that its person can see. The sum tells an open page that something is new.
    version bigint NOT NULL DEFAULT 1,
    -- The order they came in, which the time alone doesn't tell.
    number bigint GENERATED ALWAYS AS IDENTITY,
    FOREIGN KEY (campaign_id, workspace_id) REFERENCES campaigns (id, workspace_id) ON DELETE CASCADE
);
CREATE INDEX agent_requests_person ON agent_requests (requested_by, campaign_id, number);
CREATE INDEX agent_requests_campaign ON agent_requests (campaign_id);
-- Checking the same card twice at once would give the same answer twice.
CREATE UNIQUE INDEX agent_requests_one_recheck ON agent_requests (requested_by, campaign_id, node_id)
    WHERE kind = 'reverify' AND status IN ('queued', 'claimed');

-- Who worked on a request. An older claim stays, so that its agent can be told why it is refused.
CREATE TABLE request_claims (
    number bigint PRIMARY KEY,
    request_id uuid NOT NULL REFERENCES agent_requests ON DELETE CASCADE,
    token_id uuid REFERENCES mcp_tokens ON DELETE SET NULL,
    claimed_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX request_claims_request ON request_claims (request_id);
CREATE INDEX request_claims_token ON request_claims (token_id);
