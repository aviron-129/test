-- Вымышленные студенты, группы и тесты: каждая такая запись отмечена, чтобы
-- убрать их все разом и не задеть настоящие.

CREATE TABLE demo_records (
  kind          TEXT NOT NULL CHECK (kind IN ('user','group','subject','topic','question','test','assignment')),
  id            INTEGER NOT NULL,
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
  PRIMARY KEY (kind, id)
) STRICT, WITHOUT ROWID;
CREATE INDEX demo_records_dept ON demo_records(department_id, kind);

-- SQLite выдаёт номера удалённых строк заново: отметка уходит вместе с записью,
-- иначе она досталась бы настоящей.
CREATE TRIGGER demo_user_gone AFTER DELETE ON users
BEGIN DELETE FROM demo_records WHERE kind = 'user' AND id = OLD.id; END;
CREATE TRIGGER demo_group_gone AFTER DELETE ON groups
BEGIN DELETE FROM demo_records WHERE kind = 'group' AND id = OLD.id; END;
CREATE TRIGGER demo_subject_gone AFTER DELETE ON subjects
BEGIN DELETE FROM demo_records WHERE kind = 'subject' AND id = OLD.id; END;
CREATE TRIGGER demo_topic_gone AFTER DELETE ON topics
BEGIN DELETE FROM demo_records WHERE kind = 'topic' AND id = OLD.id; END;
CREATE TRIGGER demo_question_gone AFTER DELETE ON questions
BEGIN DELETE FROM demo_records WHERE kind = 'question' AND id = OLD.id; END;
CREATE TRIGGER demo_test_gone AFTER DELETE ON tests
BEGIN DELETE FROM demo_records WHERE kind = 'test' AND id = OLD.id; END;
CREATE TRIGGER demo_assignment_gone AFTER DELETE ON assignments
BEGIN DELETE FROM demo_records WHERE kind = 'assignment' AND id = OLD.id; END;

-- Новые действия 'demo_fill' и 'demo_clear'. CHECK в SQLite меняется только
-- пересозданием таблицы, как в 0006.
CREATE TABLE audit_log_new (
  id          INTEGER PRIMARY KEY,
  actor_id    INTEGER REFERENCES users(id) ON DELETE RESTRICT, -- NULL: консольная команда
  action      TEXT NOT NULL CHECK (action IN (
                'user_create','user_import','password_reset','user_block','user_unblock',
                'department_create','department_update','group_create',
                'group_member_add','group_member_remove',
                'score_override','test_publish','login_failed_lockout','login_from_list',
                'demo_fill','demo_clear')),
  target_user_id INTEGER REFERENCES users(id) ON DELETE RESTRICT,
  department_id  INTEGER REFERENCES departments(id) ON DELETE RESTRICT,
  detail      TEXT CHECK (detail IS NULL OR json_valid(detail)),
  created_at  INTEGER NOT NULL
) STRICT;
INSERT INTO audit_log_new (id, actor_id, action, target_user_id, department_id, detail, created_at)
  SELECT id, actor_id, action, target_user_id, department_id, detail, created_at FROM audit_log;
DROP TABLE audit_log;
ALTER TABLE audit_log_new RENAME TO audit_log;
CREATE INDEX audit_dept_time ON audit_log(department_id, created_at DESC);
CREATE INDEX audit_target ON audit_log(target_user_id, created_at DESC);
CREATE INDEX audit_actor ON audit_log(actor_id);

CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;
-- Удалить можно только записи о вымышленных: иначе их самих не удалить.
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log
WHEN NOT EXISTS (SELECT 1 FROM demo_records WHERE kind = 'user' AND id IN (OLD.actor_id, OLD.target_user_id))
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;
