-- Вход из списка (DEMO_LOGIN): вход без пароля помечен в сессии и в журнале.

-- 0: вошли из списка. Такая сессия действует, только пока DEMO_LOGIN включён.
ALTER TABLE sessions ADD COLUMN by_password INTEGER NOT NULL DEFAULT 1 CHECK (by_password IN (0,1));

-- Новое действие 'login_from_list'. CHECK в SQLite меняется только пересозданием
-- таблицы. Строки переносятся с прежними id, на audit_log никто не ссылается.
CREATE TABLE audit_log_new (
  id          INTEGER PRIMARY KEY,
  actor_id    INTEGER REFERENCES users(id) ON DELETE RESTRICT, -- NULL: консольная команда
  action      TEXT NOT NULL CHECK (action IN (
                'user_create','user_import','password_reset','user_block','user_unblock',
                'department_create','department_update','group_create',
                'group_member_add','group_member_remove',
                'score_override','test_publish','login_failed_lockout','login_from_list')),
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

CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;
