-- How Redthread looks for this person.
ALTER TABLE users ADD COLUMN theme text NOT NULL DEFAULT 'casebook'
    CHECK (theme IN ('casebook', 'clean', 'detective'));
