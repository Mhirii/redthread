-- What an AI agent sends to act for a person. They don't expire.
CREATE TABLE mcp_tokens (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    name text NOT NULL,
    token_hash bytea NOT NULL UNIQUE,
    -- Whether it may accept suggestions.
    approve boolean NOT NULL DEFAULT false,
    -- Whether it sees only what a client sees.
    public_only boolean NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz,
    revoked_at timestamptz
);
CREATE INDEX mcp_tokens_user_id ON mcp_tokens (user_id);
CREATE INDEX mcp_tokens_revoked_at ON mcp_tokens (revoked_at) WHERE revoked_at IS NOT NULL;
