INSERT INTO reports (campaign_id, workspace_id, timezone)
    SELECT id, workspace_id, 'Europe/Zurich' FROM campaigns LIMIT 1;
