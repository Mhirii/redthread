INSERT INTO incident_cards (campaign_id, workspace_id, node_id, run_id, path, signal, starts_at, ends_at)
    SELECT campaign_id, workspace_id, gen_random_uuid(), id, '{Shoppers,Login}', 'errors', now(), now() FROM runs LIMIT 1;
