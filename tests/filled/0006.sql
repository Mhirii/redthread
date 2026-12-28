INSERT INTO label_choices (run_id, workspace_id, label, element_id, created_by)
    SELECT id, workspace_id, 'Pay', gen_random_uuid(), created_by FROM runs LIMIT 1;
INSERT INTO dependency_answers (run_id, workspace_id, dependency_id, holds, created_by)
    SELECT id, workspace_id, gen_random_uuid(), false, created_by FROM runs LIMIT 1;
