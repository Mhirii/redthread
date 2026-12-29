INSERT INTO script_answers (project_id, workspace_id, content_hash, reads, sets, created_by)
    SELECT c.project_id, r.workspace_id, 'a1', '{}', '{token}', r.created_by
    FROM runs r JOIN campaigns c ON c.id = r.campaign_id LIMIT 1;
