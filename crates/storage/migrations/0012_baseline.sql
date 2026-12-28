-- What the other runs are compared with when this one is the baseline of its campaign. It belongs to
-- the last result, like its keys, and every run has one, because its kind can still change.
ALTER TABLE analyses ADD COLUMN summary jsonb;
