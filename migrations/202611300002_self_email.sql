ALTER TABLE student_roster ALTER COLUMN email DROP NOT NULL;
ALTER TABLE students ADD COLUMN pending_email text;
