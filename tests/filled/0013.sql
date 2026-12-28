UPDATE analyses SET guess = '[{"kind": "ramp_up", "window": {"start": 0, "end": 60000}, "users": 5}, {"kind": "steady", "window": {"start": 60000, "end": 600000}, "users": 5}]';
INSERT INTO phase_edges (run_id, workspace_id, moved, made_for, created_by)
    SELECT runs.id, runs.workspace_id, jsonb_build_object('edges', '[70000]'::jsonb, 'guess', analyses.guess), '[]', runs.created_by
    FROM runs JOIN analyses ON analyses.run_id = runs.id LIMIT 1;
