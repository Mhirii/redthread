INSERT INTO boards (campaign_id, workspace_id, seq, format, board)
    SELECT id, workspace_id, 1, 2, '{"seq":1,"problems":{},"nodes":{},"links":{},"paragraphs":{},"proposals":{}}' FROM campaigns LIMIT 1;
INSERT INTO board_records (campaign_id, workspace_id, seq, batch_id, user_id, record)
    SELECT id, workspace_id, 1, gen_random_uuid(), created_by, '{"format":2,"seq":1}' FROM campaigns LIMIT 1;
