-- What the client agreed on, for all runs of a campaign.
ALTER TABLE campaigns
    ADD COLUMN slas jsonb,
    -- The campaign they were copied from. It can go away, the copy stays.
    ADD COLUMN slas_from uuid REFERENCES campaigns ON DELETE SET NULL,
    -- A copy doesn't count until a person says that it fits.
    ADD COLUMN slas_confirmed boolean NOT NULL DEFAULT false,
    ADD COLUMN method text NOT NULL DEFAULT 'default' CHECK (method IN ('default')),
    ADD CHECK (slas IS NOT NULL OR NOT slas_confirmed);
CREATE INDEX campaigns_slas_from ON campaigns (slas_from);
