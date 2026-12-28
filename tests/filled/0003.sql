INSERT INTO files (id, workspace_id, run_id, name, kind, size, injector, state, object_key, upload_id, created_by) VALUES
    ('00000000-0000-4000-8000-000000000061', '00000000-0000-4000-8000-000000000021', '00000000-0000-4000-8000-000000000051', 'checkout.jtl', 'jtl', 9000000, 'injector 1', 'uploading', 'a', 'x', '00000000-0000-4000-8000-000000000001'),
    ('00000000-0000-4000-8000-000000000062', '00000000-0000-4000-8000-000000000021', '00000000-0000-4000-8000-000000000051', 'checkout.jmx', 'jmx', 20000, NULL, 'uploaded', 'b', 'y', '00000000-0000-4000-8000-000000000001');
INSERT INTO file_parts (file_id, workspace_id, number, tag) VALUES
    ('00000000-0000-4000-8000-000000000061', '00000000-0000-4000-8000-000000000021', 2, 'a tag');
