-- Этап 2: предметы и темы кафедры (spec/02-db-schema.md, «Предметы, темы, группы»).
-- Отличия от схемы: ограничения длины названий, как у кафедр.

CREATE TABLE subjects (
  id            INTEGER PRIMARY KEY,
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
  name_ru       TEXT NOT NULL CHECK (length(name_ru) BETWEEN 1 AND 200),
  name_uz       TEXT CHECK (name_uz IS NULL OR length(name_uz) BETWEEN 1 AND 200),
  name_en       TEXT CHECK (name_en IS NULL OR length(name_en) BETWEEN 1 AND 200),
  status        TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','archived')),
  created_at    INTEGER NOT NULL,
  UNIQUE (department_id, name_ru)
) STRICT;

CREATE TABLE topics (
  id          INTEGER PRIMARY KEY,
  subject_id  INTEGER NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  position    INTEGER NOT NULL DEFAULT 0,
  UNIQUE (subject_id, name)
) STRICT;
CREATE INDEX topics_subject ON topics(subject_id, position);

-- Предмет не переезжает на другую кафедру: на него будут ссылаться вопросы и тесты кафедры.
CREATE TRIGGER subjects_department_immutable BEFORE UPDATE OF department_id ON subjects
WHEN NEW.department_id <> OLD.department_id
BEGIN SELECT RAISE(ABORT, 'department is immutable'); END;
