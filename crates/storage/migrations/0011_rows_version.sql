-- The version of the analysis that the stored rows are right for. New limits raise both, because the
-- rows don't depend on them. Everything else only raises the version, so the rows are written again.
ALTER TABLE analyses ADD COLUMN rows_version integer;
