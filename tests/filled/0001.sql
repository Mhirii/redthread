INSERT INTO users (id, email, password_hash) VALUES
    ('00000000-0000-4000-8000-000000000001', 'ada@example.com', 'not a hash'),
    ('00000000-0000-4000-8000-000000000002', 'bob@example.com', 'not a hash');
INSERT INTO sessions (id, user_id, label, token_hash, expires_at, revoked_at) VALUES
    ('00000000-0000-4000-8000-000000000011', '00000000-0000-4000-8000-000000000001', 'Chrome on Windows', '\x01', now(), NULL),
    ('00000000-0000-4000-8000-000000000012', '00000000-0000-4000-8000-000000000001', 'Firefox on Linux', '\x02', now(), now());
INSERT INTO login_attempts (address, email_hash) VALUES ('192.0.2.1', '\x03'), ('192.0.2.1', '\x03');
INSERT INTO workspaces (id, name) VALUES
    ('00000000-0000-4000-8000-000000000021', 'Team'),
    ('00000000-0000-4000-8000-000000000022', 'Other team');
INSERT INTO workspace_roles (workspace_id, user_id, role) VALUES
    ('00000000-0000-4000-8000-000000000021', '00000000-0000-4000-8000-000000000001', 'admin'),
    ('00000000-0000-4000-8000-000000000022', '00000000-0000-4000-8000-000000000001', 'view');
