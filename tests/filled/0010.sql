INSERT INTO analyses (run_id, workspace_id, state, calculation, rows_key, object_key, written)
    SELECT id, workspace_id, 'read', 1, 'project/rows/run/1', 'project/analyses/run/1',
        ARRAY['project/rows/run/1/rows', 'project/analyses/run/1'] FROM runs LIMIT 1;
