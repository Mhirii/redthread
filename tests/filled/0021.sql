INSERT INTO reconciles (id, campaign_id, workspace_id, started_by, has_changes, proposals, facts, request_id)
    SELECT gen_random_uuid(), campaign_id, workspace_id, requested_by, true, '{}', '[]', id FROM agent_requests LIMIT 1;
INSERT INTO board_runs (run_id, workspace_id, version)
    SELECT id, workspace_id, 1 FROM runs LIMIT 1;
