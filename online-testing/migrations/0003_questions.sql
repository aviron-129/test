-- Этап 3: банк вопросов и файлы (spec/02-db-schema.md, «Файлы», «Банк вопросов»).

CREATE TABLE media (
  id           INTEGER PRIMARY KEY,
  sha256       BLOB NOT NULL UNIQUE CHECK (length(sha256) = 32),
  mime         TEXT NOT NULL CHECK (mime IN ('image/png','image/jpeg','image/webp','image/svg+xml')),
  size_bytes   INTEGER NOT NULL CHECK (size_bytes BETWEEN 1 AND 5242880),
  width        INTEGER NOT NULL CHECK (width > 0),
  height       INTEGER NOT NULL CHECK (height > 0),
  uploaded_by  INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  created_at   INTEGER NOT NULL
) STRICT;

CREATE TABLE questions (
  id            INTEGER PRIMARY KEY,
  owner_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
  subject_id    INTEGER NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  topic_id      INTEGER REFERENCES topics(id) ON DELETE SET NULL,
  scope         TEXT NOT NULL DEFAULT 'personal' CHECK (scope IN ('personal','department')),
  status        TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','archived')),
  copied_from   INTEGER REFERENCES questions(id) ON DELETE SET NULL,
  title         TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
) STRICT;
CREATE INDEX questions_owner ON questions(owner_id, status, subject_id);
CREATE INDEX questions_dept_bank ON questions(department_id, subject_id, topic_id)
  WHERE scope = 'department' AND status = 'active';
CREATE INDEX questions_topic ON questions(topic_id);
CREATE INDEX questions_subject ON questions(subject_id);

-- Предмет вопроса с кафедры автора (отличие: в схеме этого правила нет).
CREATE TRIGGER questions_subject_dept BEFORE INSERT ON questions
WHEN (SELECT department_id FROM subjects WHERE id = NEW.subject_id) <> NEW.department_id
BEGIN SELECT RAISE(ABORT, 'subject of other department'); END;
CREATE TRIGGER questions_subject_dept_upd BEFORE UPDATE OF subject_id, department_id ON questions
WHEN (SELECT department_id FROM subjects WHERE id = NEW.subject_id) <> NEW.department_id
BEGIN SELECT RAISE(ABORT, 'subject of other department'); END;
-- Тема из того же предмета.
CREATE TRIGGER questions_topic_subject BEFORE INSERT ON questions
WHEN NEW.topic_id IS NOT NULL AND (SELECT subject_id FROM topics WHERE id = NEW.topic_id) <> NEW.subject_id
BEGIN SELECT RAISE(ABORT, 'topic of other subject'); END;
CREATE TRIGGER questions_topic_subject_upd BEFORE UPDATE OF topic_id, subject_id ON questions
WHEN NEW.topic_id IS NOT NULL AND (SELECT subject_id FROM topics WHERE id = NEW.topic_id) <> NEW.subject_id
BEGIN SELECT RAISE(ABORT, 'topic of other subject'); END;

CREATE TABLE question_versions (
  id           INTEGER PRIMARY KEY,
  question_id  INTEGER NOT NULL REFERENCES questions(id) ON DELETE RESTRICT,
  version_no   INTEGER NOT NULL CHECK (version_no >= 1),
  kind         TEXT NOT NULL CHECK (kind IN
                 ('single','multiple','number','formula','short_text','matching','ordering','open')),
  body         TEXT NOT NULL CHECK (json_valid(body)),
  params       TEXT CHECK (params IS NULL OR json_valid(params)),
  answer_key   TEXT NOT NULL CHECK (json_valid(answer_key)),
  default_points REAL NOT NULL CHECK (default_points > 0),
  partial_credit INTEGER NOT NULL DEFAULT 0 CHECK (partial_credit IN (0,1)),
  allow_photo  INTEGER NOT NULL DEFAULT 0 CHECK (allow_photo IN (0,1)),
  created_by   INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  created_at   INTEGER NOT NULL,
  UNIQUE (question_id, version_no)
) STRICT;
