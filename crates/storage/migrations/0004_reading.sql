ALTER TABLE files
    -- How far reading an uploaded file is.
    ADD COLUMN reading text NOT NULL DEFAULT 'waiting'
        CHECK (reading IN ('waiting', 'reading', 'read', 'refused', 'failed')),
    -- Goes up each time the file has to be read again. A result with an older one is dropped.
    ADD COLUMN reading_version integer NOT NULL DEFAULT 1,
    -- Counted here and before reading, because the queue forgets a try whose worker died.
    ADD COLUMN starts integer NOT NULL DEFAULT 0,
    ADD COLUMN bytes_read bigint NOT NULL DEFAULT 0,
    ADD COLUMN read_settings jsonb NOT NULL
        DEFAULT '{"timezone": null, "date_order": null, "row_time": "start", "accept_broken": false}',
    -- Stays stored, and counts for nothing.
    ADD COLUMN left_out boolean NOT NULL DEFAULT false,
    ADD COLUMN outcome jsonb,
    -- SHA-256 of the file as it was uploaded. Files of one project with the same one share their
    -- object in S3.
    ADD COLUMN hash bytea,
    -- Its run has the same file already.
    ADD COLUMN duplicate boolean NOT NULL DEFAULT false;
CREATE INDEX files_hash ON files (hash) WHERE hash IS NOT NULL;
