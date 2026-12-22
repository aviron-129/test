-- Этап 1: кафедры, пользователи, сессии, группы, журнал аудита.
-- Таблицы и ограничения взяты из spec/02-db-schema.md (v0.3).
-- Отличия от схемы помечены комментарием «отличие».

CREATE TABLE departments (
  id          INTEGER PRIMARY KEY,
  code        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(code) BETWEEN 1 AND 16),
  name_ru     TEXT NOT NULL CHECK (length(name_ru) BETWEEN 1 AND 200),
  name_uz     TEXT CHECK (name_uz IS NULL OR length(name_uz) BETWEEN 1 AND 200),
  name_en     TEXT CHECK (name_en IS NULL OR length(name_en) BETWEEN 1 AND 200),
  created_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE users (
  id                   INTEGER PRIMARY KEY,
  login                TEXT NOT NULL COLLATE NOCASE UNIQUE
                         CHECK (length(login) BETWEEN 3 AND 64),
  password_hash        TEXT NOT NULL CHECK (password_hash LIKE '$argon2id$%'),
  role                 TEXT NOT NULL CHECK (role IN ('admin','head','teacher','student')),
  department_id        INTEGER REFERENCES departments(id) ON DELETE RESTRICT,
  last_name            TEXT NOT NULL CHECK (length(last_name) BETWEEN 1 AND 64),
  first_name           TEXT NOT NULL CHECK (length(first_name) BETWEEN 1 AND 64),
  middle_name          TEXT CHECK (middle_name IS NULL OR length(middle_name) BETWEEN 1 AND 64),
  lang                 TEXT NOT NULL DEFAULT 'ru' CHECK (lang IN ('ru','uz','en')),
  status               TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','blocked')),
  must_change_password INTEGER NOT NULL DEFAULT 1 CHECK (must_change_password IN (0,1)),
  created_by           INTEGER REFERENCES users(id) ON DELETE RESTRICT,
  created_at           INTEGER NOT NULL,
  password_changed_at  INTEGER NOT NULL,
  last_login_at        INTEGER,                  -- отличие: нужен для колонки «Последний вход» в макетах
  CHECK ((role = 'admin') = (department_id IS NULL)),
  -- создателя нет только у администраторов, созданных консольной командой
  CHECK (created_by IS NOT NULL OR role = 'admin')
) STRICT;

CREATE INDEX users_dept_role ON users(department_id, role, status);
CREATE INDEX users_created_by ON users(created_by);
CREATE INDEX users_name ON users(department_id, last_name, first_name);

CREATE TRIGGER users_role_immutable BEFORE UPDATE OF role ON users
WHEN NEW.role <> OLD.role
BEGIN SELECT RAISE(ABORT, 'role is immutable'); END;

CREATE TRIGGER users_department_immutable BEFORE UPDATE OF department_id ON users
WHEN NEW.department_id IS NOT OLD.department_id
BEGIN SELECT RAISE(ABORT, 'department is immutable'); END;

CREATE TABLE sessions (
  token_hash    BLOB PRIMARY KEY CHECK (length(token_hash) = 32),
  user_id       INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  csrf_token    BLOB NOT NULL CHECK (length(csrf_token) = 32),
  created_at    INTEGER NOT NULL,
  last_seen_at  INTEGER NOT NULL,
  expires_at    INTEGER NOT NULL,
  ip            TEXT NOT NULL,
  user_agent    TEXT NOT NULL,
  CHECK (expires_at > created_at)
) STRICT, WITHOUT ROWID;

CREATE INDEX sessions_user ON sessions(user_id);
CREATE INDEX sessions_expires ON sessions(expires_at);

CREATE TABLE groups (
  id            INTEGER PRIMARY KEY,
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 64),
  owner_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
  status        TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','archived')),
  created_at    INTEGER NOT NULL,
  UNIQUE (owner_id, name)
) STRICT;
CREATE INDEX groups_dept ON groups(department_id, status);

CREATE TABLE group_teachers (
  group_id    INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
  teacher_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  added_at    INTEGER NOT NULL,
  PRIMARY KEY (group_id, teacher_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX group_teachers_teacher ON group_teachers(teacher_id, group_id);

CREATE TABLE group_students (
  group_id    INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
  student_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  added_at    INTEGER NOT NULL,
  PRIMARY KEY (group_id, student_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX group_students_student ON group_students(student_id, group_id);

-- Роль участника группы проверяет база: внешний ключ этого не умеет.
CREATE TRIGGER group_students_role BEFORE INSERT ON group_students
WHEN (SELECT role FROM users WHERE id = NEW.student_id) <> 'student'
BEGIN SELECT RAISE(ABORT, 'not a student'); END;

CREATE TRIGGER group_teachers_role BEFORE INSERT ON group_teachers
WHEN (SELECT role FROM users WHERE id = NEW.teacher_id) NOT IN ('teacher','head')
BEGIN SELECT RAISE(ABORT, 'not a teacher'); END;

-- Участники группы только с её кафедры (отличие: в схеме этого правила нет, см. README).
CREATE TRIGGER group_students_dept BEFORE INSERT ON group_students
WHEN (SELECT department_id FROM users WHERE id = NEW.student_id)
     <> (SELECT department_id FROM groups WHERE id = NEW.group_id)
BEGIN SELECT RAISE(ABORT, 'other department'); END;

CREATE TRIGGER group_teachers_dept BEFORE INSERT ON group_teachers
WHEN (SELECT department_id FROM users WHERE id = NEW.teacher_id)
     <> (SELECT department_id FROM groups WHERE id = NEW.group_id)
BEGIN SELECT RAISE(ABORT, 'other department'); END;

CREATE TABLE audit_log (
  id          INTEGER PRIMARY KEY,
  actor_id    INTEGER REFERENCES users(id) ON DELETE RESTRICT, -- NULL: консольная команда
  action      TEXT NOT NULL CHECK (action IN (
                'user_create','user_import','password_reset','user_block','user_unblock',
                'department_create','department_update','group_create',
                'group_member_add','group_member_remove',
                'score_override','test_publish','login_failed_lockout')),
  target_user_id INTEGER REFERENCES users(id) ON DELETE RESTRICT,
  department_id  INTEGER REFERENCES departments(id) ON DELETE RESTRICT,
  detail      TEXT CHECK (detail IS NULL OR json_valid(detail)),
  created_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX audit_dept_time ON audit_log(department_id, created_at DESC);
CREATE INDEX audit_target ON audit_log(target_user_id, created_at DESC);

CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;
