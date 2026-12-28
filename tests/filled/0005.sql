UPDATE files SET main_script = true WHERE name = 'checkout.jmx';
INSERT INTO script_results (run_id, workspace_id, state, refusal)
    SELECT id, workspace_id, 'refused', '{"code": "too_large", "script": "00000000-0000-0000-0000-000000000000"}' FROM runs LIMIT 1;
