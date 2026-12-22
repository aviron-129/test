-- Гостевой режим (GUEST_MODE). Строки появляются только в отдельной демо-базе,
-- в рабочей базе эти таблицы всегда пустые: схема у обеих баз одна.

-- Гость работает от имени демо-пользователей. Язык и выбранная кафедра у
-- каждого гостя свои, иначе гости меняли бы их друг другу.
CREATE TABLE guest_sessions (
  token_hash    BLOB PRIMARY KEY REFERENCES sessions(token_hash) ON DELETE CASCADE,
  guest_no      INTEGER NOT NULL UNIQUE,
  lang          TEXT NOT NULL CHECK (lang IN ('ru','uz','en')),
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT
) STRICT, WITHOUT ROWID;

-- Студент, от имени которого гость проходит тесты: по одному на кафедру.
CREATE TABLE guest_students (
  student_id    INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  guest_no      INTEGER NOT NULL,
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
  UNIQUE (guest_no, department_id)
) STRICT;

-- Состав групп без гостей: для списков и подсчётов.
CREATE VIEW listed_group_students AS
  SELECT group_id, student_id, added_at FROM group_students
  WHERE student_id NOT IN (SELECT student_id FROM guest_students);
