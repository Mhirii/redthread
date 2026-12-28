INSERT INTO mcp_tokens (id, user_id, name, token_hash, approve, public_only, last_used_at, revoked_at) VALUES
    ('00000000-0000-4000-8000-000000001701', '00000000-0000-4000-8000-000000000001', 'Laptop', '\x11', true, false, now(), NULL),
    ('00000000-0000-4000-8000-000000001702', '00000000-0000-4000-8000-000000000001', 'Report writer', '\x12', false, true, NULL, now());
