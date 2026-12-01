ALTER TABLE students ALTER COLUMN password_hash DROP NOT NULL;
ALTER TABLE students ADD COLUMN must_change_password boolean NOT NULL DEFAULT false;
ALTER TABLE students ADD COLUMN temporary_hash text;
ALTER TABLE students ADD COLUMN temporary_expires_at timestamptz;
ALTER TABLE students ADD COLUMN last_email_at timestamptz;
