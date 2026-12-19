-- Этап 4: тесты, назначения, попытки (spec/02-db-schema.md, «Тесты и назначения», «Попытки», «Итоги»).

CREATE TABLE tests (
  id               INTEGER PRIMARY KEY,
  author_id        INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  department_id    INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
  subject_id       INTEGER NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  title            TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  content_lang     TEXT NOT NULL DEFAULT 'ru' CHECK (content_lang IN ('ru','uz','en')),
  status           TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','published','archived')),
  time_limit_sec   INTEGER CHECK (time_limit_sec IS NULL OR time_limit_sec BETWEEN 60 AND 86400),
  scoring_rule     TEXT NOT NULL DEFAULT 'best' CHECK (scoring_rule IN ('best','last')),
  allow_back       INTEGER NOT NULL DEFAULT 0 CHECK (allow_back IN (0,1)),
  review_mode      TEXT NOT NULL DEFAULT 'after_grading'
                     CHECK (review_mode IN ('after_grading','after_close','never')),
  allow_mobile     INTEGER NOT NULL DEFAULT 1 CHECK (allow_mobile IN (0,1)),
  flicker_mask     INTEGER NOT NULL DEFAULT 0 CHECK (flicker_mask IN (0,1)),
  flag_focus_losses INTEGER NOT NULL DEFAULT 3 CHECK (flag_focus_losses >= 0),
  flag_away_sec     INTEGER NOT NULL DEFAULT 30 CHECK (flag_away_sec >= 0),
  max_score        REAL NOT NULL DEFAULT 0 CHECK (max_score >= 0),
  copied_from      INTEGER REFERENCES tests(id) ON DELETE SET NULL, -- отличие: от какой редакции копия
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  published_at     INTEGER,
  CHECK ((status = 'draft') = (published_at IS NULL))
) STRICT;
CREATE INDEX tests_author ON tests(author_id, status);
CREATE INDEX tests_dept ON tests(department_id, subject_id);

CREATE TRIGGER tests_subject_dept BEFORE INSERT ON tests
WHEN (SELECT department_id FROM subjects WHERE id = NEW.subject_id) <> NEW.department_id
BEGIN SELECT RAISE(ABORT, 'subject of other department'); END;

CREATE TABLE test_items (
  id                   INTEGER PRIMARY KEY,
  test_id              INTEGER NOT NULL REFERENCES tests(id) ON DELETE CASCADE,
  position             INTEGER NOT NULL CHECK (position >= 0),
  question_version_id  INTEGER REFERENCES question_versions(id) ON DELETE RESTRICT,
  pool_topic_id        INTEGER REFERENCES topics(id) ON DELETE RESTRICT,
  pool_count           INTEGER CHECK (pool_count IS NULL OR pool_count > 0),
  points               REAL NOT NULL CHECK (points > 0),
  shuffle_options      INTEGER NOT NULL DEFAULT 1 CHECK (shuffle_options IN (0,1)),
  UNIQUE (test_id, position),
  CHECK ( (question_version_id IS NOT NULL AND pool_topic_id IS NULL AND pool_count IS NULL)
       OR (question_version_id IS NULL AND pool_topic_id IS NOT NULL AND pool_count IS NOT NULL) )
) STRICT;
CREATE INDEX test_items_qv ON test_items(question_version_id);
CREATE INDEX test_items_topic ON test_items(pool_topic_id);

-- Опубликованный тест не меняется.
CREATE TRIGGER test_items_frozen_ins BEFORE INSERT ON test_items
WHEN (SELECT status FROM tests WHERE id = NEW.test_id) <> 'draft'
BEGIN SELECT RAISE(ABORT, 'test is published'); END;
CREATE TRIGGER test_items_frozen_upd BEFORE UPDATE ON test_items
WHEN (SELECT status FROM tests WHERE id = OLD.test_id) <> 'draft'
BEGIN SELECT RAISE(ABORT, 'test is published'); END;
CREATE TRIGGER test_items_frozen_del BEFORE DELETE ON test_items
WHEN (SELECT status FROM tests WHERE id = OLD.test_id) <> 'draft'
BEGIN SELECT RAISE(ABORT, 'test is published'); END;

CREATE TABLE assignments (
  id          INTEGER PRIMARY KEY,
  test_id     INTEGER NOT NULL REFERENCES tests(id) ON DELETE RESTRICT,
  group_id    INTEGER NOT NULL REFERENCES groups(id) ON DELETE RESTRICT,
  opens_at    INTEGER,
  closes_at   INTEGER,
  created_by  INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  created_at  INTEGER NOT NULL,
  status      TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','closed','cancelled')),
  CHECK (opens_at IS NULL OR closes_at IS NULL OR closes_at > opens_at)
) STRICT;
CREATE UNIQUE INDEX assignments_one_active ON assignments(test_id, group_id) WHERE status = 'active';
CREATE INDEX assignments_group ON assignments(group_id, status);
CREATE INDEX assignments_test ON assignments(test_id);

-- Назначать можно только опубликованный тест.
CREATE TRIGGER assignments_published BEFORE INSERT ON assignments
WHEN (SELECT status FROM tests WHERE id = NEW.test_id) <> 'published'
BEGIN SELECT RAISE(ABORT, 'test is not published'); END;

CREATE TABLE attempts (
  id              INTEGER PRIMARY KEY,
  assignment_id   INTEGER NOT NULL REFERENCES assignments(id) ON DELETE RESTRICT,
  student_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  attempt_no      INTEGER NOT NULL CHECK (attempt_no >= 1),
  status          TEXT NOT NULL DEFAULT 'in_progress'
                    CHECK (status IN ('in_progress','submitted','expired','graded')),
  seed            INTEGER NOT NULL,
  started_at      INTEGER NOT NULL,
  deadline_at     INTEGER,
  device          TEXT NOT NULL CHECK (device IN ('desktop','phone','tablet')),
  finished_at     INTEGER,
  current_pos     INTEGER NOT NULL DEFAULT 0 CHECK (current_pos >= 0),
  last_heartbeat_at INTEGER NOT NULL,
  connection_lost INTEGER NOT NULL DEFAULT 0 CHECK (connection_lost IN (0,1)), -- отличие: разрыв уже записан
  session_hash    BLOB NOT NULL,
  auto_score      REAL NOT NULL DEFAULT 0 CHECK (auto_score >= 0),
  manual_score    REAL NOT NULL DEFAULT 0 CHECK (manual_score >= 0),
  max_score       REAL NOT NULL CHECK (max_score >= 0),
  pending_manual  INTEGER NOT NULL DEFAULT 0 CHECK (pending_manual >= 0),
  events_count    INTEGER NOT NULL DEFAULT 0 CHECK (events_count >= 0),   -- отличие: лимит 5000
  focus_losses    INTEGER NOT NULL DEFAULT 0,
  away_ms         INTEGER NOT NULL DEFAULT 0,
  blocked_actions INTEGER NOT NULL DEFAULT 0,
  fullscreen_exits INTEGER NOT NULL DEFAULT 0,
  flagged         INTEGER NOT NULL DEFAULT 0 CHECK (flagged IN (0,1)),
  UNIQUE (assignment_id, student_id, attempt_no),
  CHECK ((status = 'in_progress') = (finished_at IS NULL)),
  CHECK (status <> 'graded' OR pending_manual = 0),
  CHECK (auto_score + manual_score <= max_score + 0.0001)
) STRICT;
CREATE UNIQUE INDEX attempts_one_active ON attempts(assignment_id, student_id) WHERE status = 'in_progress';
CREATE INDEX attempts_student ON attempts(student_id, started_at DESC);
CREATE INDEX attempts_assignment ON attempts(assignment_id, student_id);
CREATE INDEX attempts_pending ON attempts(assignment_id) WHERE pending_manual > 0;
CREATE INDEX attempts_deadline ON attempts(deadline_at) WHERE status = 'in_progress';
CREATE INDEX attempts_heartbeat ON attempts(last_heartbeat_at) WHERE status = 'in_progress';

CREATE TABLE attempt_questions (
  attempt_id          INTEGER NOT NULL REFERENCES attempts(id) ON DELETE CASCADE,
  position            INTEGER NOT NULL CHECK (position >= 0),
  question_version_id INTEGER NOT NULL REFERENCES question_versions(id) ON DELETE RESTRICT,
  param_values        TEXT CHECK (param_values IS NULL OR json_valid(param_values)),
  option_order        TEXT CHECK (option_order IS NULL OR json_valid(option_order)),
  max_points          REAL NOT NULL CHECK (max_points > 0),
  image_sha256        BLOB,
  PRIMARY KEY (attempt_id, position)
) STRICT, WITHOUT ROWID;
CREATE INDEX attempt_questions_qv ON attempt_questions(question_version_id);

CREATE TABLE attempt_answers (
  attempt_id    INTEGER NOT NULL,
  position      INTEGER NOT NULL,
  answer        TEXT NOT NULL CHECK (json_valid(answer)),
  answered_at   INTEGER NOT NULL,
  grading       TEXT NOT NULL CHECK (grading IN ('auto','pending_manual','manual')),
  score         REAL CHECK (score IS NULL OR score >= 0),
  graded_by     INTEGER REFERENCES users(id) ON DELETE RESTRICT,
  graded_at     INTEGER,
  comment       TEXT,
  PRIMARY KEY (attempt_id, position),
  FOREIGN KEY (attempt_id, position) REFERENCES attempt_questions(attempt_id, position) ON DELETE CASCADE,
  CHECK ((grading = 'pending_manual') = (score IS NULL)),
  CHECK ((grading = 'manual') = (graded_by IS NOT NULL AND graded_at IS NOT NULL))
) STRICT, WITHOUT ROWID;
CREATE INDEX attempt_answers_pending ON attempt_answers(attempt_id) WHERE grading = 'pending_manual';

CREATE TRIGGER attempt_answers_max BEFORE INSERT ON attempt_answers
WHEN NEW.score IS NOT NULL AND NEW.score > (SELECT max_points FROM attempt_questions
  WHERE attempt_id = NEW.attempt_id AND position = NEW.position) + 0.0001
BEGIN SELECT RAISE(ABORT, 'score above max'); END;
CREATE TRIGGER attempt_answers_max_upd BEFORE UPDATE OF score ON attempt_answers
WHEN NEW.score IS NOT NULL AND NEW.score > (SELECT max_points FROM attempt_questions
  WHERE attempt_id = NEW.attempt_id AND position = NEW.position) + 0.0001
BEGIN SELECT RAISE(ABORT, 'score above max'); END;

CREATE TABLE attempt_events (
  id          INTEGER PRIMARY KEY,
  attempt_id  INTEGER NOT NULL REFERENCES attempts(id) ON DELETE CASCADE,
  kind        TEXT NOT NULL CHECK (kind IN (
                'fullscreen_exit','blur','tab_hidden','copy','paste','cut','select','contextmenu',
                'print','hotkey','printscreen','mouse_leave','devtools','watermark_tamper',
                'reload','resize','connection_lost','second_session','stale_answer','time_expired',
                'drag','start','submit')),
  server_ts   INTEGER NOT NULL,
  client_ts   INTEGER,
  duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
  position    INTEGER,
  detail      TEXT CHECK (detail IS NULL OR length(detail) <= 200)
) STRICT;
CREATE INDEX attempt_events_attempt ON attempt_events(attempt_id, server_ts);

CREATE TABLE assignment_results (
  assignment_id    INTEGER NOT NULL REFERENCES assignments(id) ON DELETE CASCADE,
  student_id       INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  counted_attempt_id INTEGER REFERENCES attempts(id) ON DELETE SET NULL,
  score            REAL,
  attempts_count   INTEGER NOT NULL DEFAULT 0 CHECK (attempts_count >= 0),
  any_flagged      INTEGER NOT NULL DEFAULT 0 CHECK (any_flagged IN (0,1)),
  has_pending      INTEGER NOT NULL DEFAULT 0 CHECK (has_pending IN (0,1)),
  updated_at       INTEGER NOT NULL,
  PRIMARY KEY (assignment_id, student_id),
  CHECK ((counted_attempt_id IS NULL) = (score IS NULL))
) STRICT, WITHOUT ROWID;
CREATE INDEX assignment_results_student ON assignment_results(student_id);
