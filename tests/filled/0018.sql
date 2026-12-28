INSERT INTO agent_requests (id, campaign_id, workspace_id, requested_by, kind, node_id, prompt, status, claim, started_at, heard_at, steps)
    SELECT '00000000-0000-4000-8000-000000001801', id, workspace_id, created_by, 'ask', gen_random_uuid(), 'Why?', 'claimed', nextval('request_claim_numbers'), now(), now(), '{Reading the log}' FROM campaigns LIMIT 1;
INSERT INTO request_claims (number, request_id, token_id)
    SELECT claim, id, '00000000-0000-4000-8000-000000001701' FROM agent_requests;
