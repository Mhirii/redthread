INSERT INTO messages (id, campaign_id, workspace_id, node_id, user_id, actor, body, at)
    SELECT gen_random_uuid(), id, workspace_id, gen_random_uuid(), created_by, '{"type":"person"}', 'Why?', now() FROM campaigns LIMIT 1;
