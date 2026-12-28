ALTER TABLE files DROP CONSTRAINT files_kind_check;
ALTER TABLE files
    ADD CONSTRAINT files_kind_check CHECK (kind IN ('jtl', 'jmx', 'metrics', 'picture'));
