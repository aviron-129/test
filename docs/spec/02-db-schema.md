# Схема базы данных

Версия 0.3, 18.12.2026. СУБД: SQLite 3.45+ в режиме WAL (обоснование в 01-tz.md, раздел 2.1). **[Д]** — допущение.

## Общие правила

- Все таблицы `STRICT`: SQLite проверяет типы столбцов.
- `PRAGMA foreign_keys = ON` при каждом подключении. Каждый внешний ключ имеет явное `ON DELETE`.
- Время хранится как `INTEGER` — миллисекунды Unix, UTC. Отображение в местном времени делает интерфейс.
- Первичные ключи `INTEGER` (внутренние, быстрые соединения). В адресах страниц они видны, поэтому **каждый** доступ по id проходит проверку области (кафедра, группа, автор). Перебор id ничего не даёт без прав.
- Состояния моделируются столбцом `status` с `CHECK` на допустимые значения, а не набором флагов.
- Удаления пользователей, вопросов, тестов нет: используется `status = 'blocked' / 'archived'`. Запросы в интерфейсе явно выбирают активные записи. Это осознанный выбор: результаты студентов должны ссылаться на исходные объекты.
- JSON (`TEXT` с `CHECK (json_valid(...))`) используется только для содержимого вопроса и ответа, которое по природе разное у разных типов вопросов. Всё, по чему идёт поиск или фильтр, вынесено в обычные столбцы.

## Диаграмма связей (упрощённо)

```
departments 1─* users (head, teacher, student)
departments 1─* subjects 1─* topics
users(teacher) 1─* groups ─* group_teachers *─ users(teacher)
groups ─* group_students *─ users(student)
users(teacher) 1─* questions 1─* question_versions
questions *─1 subjects, *─0..1 topics
tests *─1 subjects, *─1 users(author)
tests 1─* test_items (конкретная версия вопроса | раздел «N из темы»)
tests 1─* assignments *─1 groups
assignments 1─* attempts *─1 users(student)
attempts 1─* attempt_questions 1─1 attempt_answers
attempts 1─* attempt_events
assignments × students → assignment_results (итог, материализован)
users 1─* sessions;  audit_log;  media
```

## Таблицы

### Кафедры, пользователи, сессии

```sql
CREATE TABLE departments (
  id          INTEGER PRIMARY KEY,
  code        TEXT NOT NULL UNIQUE CHECK (length(code) BETWEEN 1 AND 16),
  name_ru     TEXT NOT NULL CHECK (length(name_ru) > 0),
  name_uz     TEXT,                      -- NULL: перевод не заполнен
  name_en     TEXT,
  created_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE users (
  id                   INTEGER PRIMARY KEY,
  login                TEXT NOT NULL COLLATE NOCASE UNIQUE
                         CHECK (length(login) BETWEEN 3 AND 64),
  password_hash        TEXT NOT NULL,            -- argon2id PHC-строка
  role                 TEXT NOT NULL CHECK (role IN ('admin','head','teacher','student')),
  department_id        INTEGER REFERENCES departments(id) ON DELETE RESTRICT,
  last_name            TEXT NOT NULL CHECK (length(last_name) > 0),
  first_name           TEXT NOT NULL CHECK (length(first_name) > 0),
  middle_name          TEXT,                     -- NULL: отчества нет
  lang                 TEXT NOT NULL DEFAULT 'ru' CHECK (lang IN ('ru','uz','en')),
  status               TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','blocked')),
  must_change_password INTEGER NOT NULL DEFAULT 1 CHECK (must_change_password IN (0,1)),
  created_by           INTEGER REFERENCES users(id) ON DELETE RESTRICT, -- NULL только у первого админа
  created_at           INTEGER NOT NULL,
  password_changed_at  INTEGER NOT NULL,
  -- у админа нет кафедры, у всех остальных есть
  CHECK ((role = 'admin') = (department_id IS NULL))
) STRICT;

CREATE INDEX users_dept_role ON users(department_id, role, status);
CREATE INDEX users_created_by ON users(created_by);
CREATE INDEX users_name ON users(department_id, last_name, first_name);
-- руководителей на кафедре может быть несколько (v0.2), ограничения на их число нет

CREATE TABLE sessions (
  token_hash    BLOB PRIMARY KEY CHECK (length(token_hash) = 32), -- SHA-256 токена из cookie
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
CREATE INDEX sessions_expires ON sessions(expires_at);  -- чистка просроченных
```

`last_seen_at` обновляется не чаще раза в минуту, чтобы пульс теста не писал в базу на каждом запросе.

### Предметы, темы, группы

```sql
CREATE TABLE subjects (
  id            INTEGER PRIMARY KEY,
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT,
  name_ru       TEXT NOT NULL CHECK (length(name_ru) > 0),
  name_uz       TEXT,
  name_en       TEXT,
  status        TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','archived')),
  created_at    INTEGER NOT NULL,
  UNIQUE (department_id, name_ru)
) STRICT;

CREATE TABLE topics (
  id          INTEGER PRIMARY KEY,
  subject_id  INTEGER NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  name        TEXT NOT NULL CHECK (length(name) > 0),
  position    INTEGER NOT NULL DEFAULT 0,
  UNIQUE (subject_id, name)
) STRICT;

CREATE TABLE groups (
  id            INTEGER PRIMARY KEY,
  name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 64),
  owner_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT, -- преподаватель-создатель
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT, -- кафедра владельца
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
```

Владелец группы тоже записывается в `group_teachers` (одна проверка прав «преподаватель группы» вместо двух). Что роль в `teacher_id` действительно `teacher`, а в `student_id` `student`, SQLite внешним ключом не проверит; это делают триггеры:

```sql
CREATE TRIGGER group_students_role BEFORE INSERT ON group_students
WHEN (SELECT role FROM users WHERE id = NEW.student_id) <> 'student'
BEGIN SELECT RAISE(ABORT, 'not a student'); END;

CREATE TRIGGER group_teachers_role BEFORE INSERT ON group_teachers
WHEN (SELECT role FROM users WHERE id = NEW.teacher_id) NOT IN ('teacher','head')
BEGIN SELECT RAISE(ABORT, 'not a teacher'); END;
```

Роль пользователя после создания не меняется **[Д]**, поэтому триггеров на `UPDATE users.role` достаточно одного запрещающего:

```sql
CREATE TRIGGER users_role_immutable BEFORE UPDATE OF role ON users
WHEN NEW.role <> OLD.role
BEGIN SELECT RAISE(ABORT, 'role is immutable'); END;
```

### Файлы

```sql
CREATE TABLE media (
  id           INTEGER PRIMARY KEY,
  sha256       BLOB NOT NULL UNIQUE CHECK (length(sha256) = 32), -- файл лежит в media/ab/cd/<hex>
  mime         TEXT NOT NULL CHECK (mime IN ('image/png','image/jpeg','image/webp','image/svg+xml')),
  size_bytes   INTEGER NOT NULL CHECK (size_bytes BETWEEN 1 AND 5242880),
  width        INTEGER NOT NULL CHECK (width > 0),
  height       INTEGER NOT NULL CHECK (height > 0),
  uploaded_by  INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  created_at   INTEGER NOT NULL
) STRICT;
```

Файлы адресуются по хэшу: одинаковая картинка хранится один раз. SVG от пользователей не принимается (только от собственного рендера формул и графиков) **[Д]**, чтобы не было скриптов внутри SVG. Отдаются файлы через сервер с проверкой прав, а не статической раздачей папки.

### Банк вопросов

```sql
CREATE TABLE questions (
  id            INTEGER PRIMARY KEY,
  owner_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,     -- автор
  department_id INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT, -- кафедра автора
  subject_id    INTEGER NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  topic_id      INTEGER REFERENCES topics(id) ON DELETE SET NULL,            -- NULL: без темы
  scope         TEXT NOT NULL DEFAULT 'personal' CHECK (scope IN ('personal','department')),
  status        TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','archived')),
  copied_from   INTEGER REFERENCES questions(id) ON DELETE SET NULL,         -- если скопирован из кафедрального
  title         TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),      -- короткое имя для списков
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
) STRICT;

CREATE INDEX questions_owner ON questions(owner_id, status, subject_id);
CREATE INDEX questions_dept_bank ON questions(department_id, subject_id, topic_id)
  WHERE scope = 'department' AND status = 'active';
CREATE INDEX questions_topic ON questions(topic_id);

CREATE TABLE question_versions (
  id           INTEGER PRIMARY KEY,
  question_id  INTEGER NOT NULL REFERENCES questions(id) ON DELETE RESTRICT,
  version_no   INTEGER NOT NULL CHECK (version_no >= 1),
  kind         TEXT NOT NULL CHECK (kind IN
                 ('single','multiple','number','formula','short_text','matching','ordering','open')),
  body         TEXT NOT NULL CHECK (json_valid(body)),   -- блоки: текст, LaTeX, media_id, график; варианты
  params       TEXT CHECK (params IS NULL OR json_valid(params)), -- переменные и диапазоны; NULL: без параметров
  answer_key   TEXT NOT NULL CHECK (json_valid(answer_key)),     -- эталон, допуски; для open: критерии
  default_points REAL NOT NULL CHECK (default_points > 0),
  partial_credit INTEGER NOT NULL DEFAULT 0 CHECK (partial_credit IN (0,1)),
  allow_photo  INTEGER NOT NULL DEFAULT 0 CHECK (allow_photo IN (0,1)), -- фото решения в открытом ответе
  created_by   INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  created_at   INTEGER NOT NULL,
  UNIQUE (question_id, version_no)
) STRICT;
```

Правило версий: если текущая версия уже попала хоть в одну попытку (`EXISTS` в `attempt_questions`), сохранение создаёт новую строку `version_no + 1`; иначе правится текущая. Текущая версия = максимальный `version_no` (индекс `UNIQUE` покрывает этот запрос).

Формат `body` и `answer_key` описывается JSON-схемой и проверяется в Rust при сохранении (serde с `deny_unknown_fields`). Пример для типа «число»:

```json
body:   {"blocks":[{"t":"text","v":"Тело массой "},{"t":"var","v":"m"},{"t":"text","v":" кг ..."}]}
params: {"m":{"min":2,"max":9,"step":1},"v":{"min":3,"max":12,"step":1}}
answer_key: {"expr":"m*v^2/2","tol_abs":0.01}
```

### Тесты и назначения

```sql
CREATE TABLE tests (
  id               INTEGER PRIMARY KEY,
  author_id        INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  department_id    INTEGER NOT NULL REFERENCES departments(id) ON DELETE RESTRICT, -- кафедра автора
  subject_id       INTEGER NOT NULL REFERENCES subjects(id) ON DELETE RESTRICT,
  title            TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  content_lang     TEXT NOT NULL CHECK (content_lang IN ('ru','uz','en')),
  status           TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','published','archived')),
  time_limit_sec   INTEGER CHECK (time_limit_sec IS NULL OR time_limit_sec BETWEEN 60 AND 86400), -- NULL: без лимита
  scoring_rule     TEXT NOT NULL DEFAULT 'best' CHECK (scoring_rule IN ('best','last')),
  allow_back       INTEGER NOT NULL DEFAULT 0 CHECK (allow_back IN (0,1)),
  review_mode      TEXT NOT NULL DEFAULT 'after_grading'
                     CHECK (review_mode IN ('after_grading','after_close','never')),
  allow_mobile     INTEGER NOT NULL DEFAULT 1 CHECK (allow_mobile IN (0,1)), -- сдача с телефона (v0.3)
  flicker_mask     INTEGER NOT NULL DEFAULT 0 CHECK (flicker_mask IN (0,1)), -- эксперимент против камеры
  flag_focus_losses INTEGER NOT NULL DEFAULT 3 CHECK (flag_focus_losses >= 0), -- порог подсветки
  flag_away_sec     INTEGER NOT NULL DEFAULT 30 CHECK (flag_away_sec >= 0),
  max_score        REAL NOT NULL DEFAULT 0 CHECK (max_score >= 0), -- считается при публикации
  created_at       INTEGER NOT NULL,
  updated_at       INTEGER NOT NULL,
  published_at     INTEGER,                         -- NULL: черновик
  CHECK ((status = 'draft') = (published_at IS NULL))
) STRICT;
CREATE INDEX tests_author ON tests(author_id, status);
CREATE INDEX tests_dept ON tests(department_id, subject_id);

-- Элемент теста: либо конкретная версия вопроса, либо «N случайных из темы»
CREATE TABLE test_items (
  id                   INTEGER PRIMARY KEY,
  test_id              INTEGER NOT NULL REFERENCES tests(id) ON DELETE CASCADE,
  position             INTEGER NOT NULL CHECK (position >= 0),
  question_version_id  INTEGER REFERENCES question_versions(id) ON DELETE RESTRICT,
  pool_topic_id        INTEGER REFERENCES topics(id) ON DELETE RESTRICT,
  pool_count           INTEGER CHECK (pool_count IS NULL OR pool_count > 0),
  points               REAL NOT NULL CHECK (points > 0),   -- за каждый вопрос элемента
  shuffle_options      INTEGER NOT NULL DEFAULT 1 CHECK (shuffle_options IN (0,1)),
  UNIQUE (test_id, position),
  CHECK ( (question_version_id IS NOT NULL AND pool_topic_id IS NULL AND pool_count IS NULL)
       OR (question_version_id IS NULL AND pool_topic_id IS NOT NULL AND pool_count IS NOT NULL) )
) STRICT;
CREATE INDEX test_items_qv ON test_items(question_version_id);
CREATE INDEX test_items_topic ON test_items(pool_topic_id);
```

Опубликованный тест не меняется (проверка в сервисе и триггер `BEFORE UPDATE/INSERT/DELETE ON test_items WHEN tests.status <> 'draft'`). Правка опубликованного теста = копия с новым id **[Д]**.

```sql
CREATE TABLE assignments (
  id          INTEGER PRIMARY KEY,
  test_id     INTEGER NOT NULL REFERENCES tests(id) ON DELETE RESTRICT,
  group_id    INTEGER NOT NULL REFERENCES groups(id) ON DELETE RESTRICT,
  opens_at    INTEGER,                     -- NULL: открыт с момента назначения
  closes_at   INTEGER,                     -- NULL: открыт всегда (по умолчанию, v0.3)
  created_by  INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  created_at  INTEGER NOT NULL,
  status      TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','closed','cancelled')), -- closed: закрыт вручную
  CHECK (opens_at IS NULL OR closes_at IS NULL OR closes_at > opens_at)
) STRICT;
-- одно действующее назначение теста на группу
CREATE UNIQUE INDEX assignments_one_active ON assignments(test_id, group_id) WHERE status = 'active';
CREATE INDEX assignments_group ON assignments(group_id, status);
CREATE INDEX assignments_test ON assignments(test_id);
```

### Попытки, ответы, события

```sql
CREATE TABLE attempts (
  id              INTEGER PRIMARY KEY,
  assignment_id   INTEGER NOT NULL REFERENCES assignments(id) ON DELETE RESTRICT,
  student_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  attempt_no      INTEGER NOT NULL CHECK (attempt_no >= 1),
  status          TEXT NOT NULL DEFAULT 'in_progress'
                    CHECK (status IN ('in_progress','submitted','expired','graded')),
  seed            INTEGER NOT NULL,            -- для воспроизводимой генерации чисел и порядка
  started_at      INTEGER NOT NULL,
  deadline_at     INTEGER,                     -- NULL: нет ни лимита времени, ни даты закрытия
  device          TEXT NOT NULL CHECK (device IN ('desktop','phone','tablet')),
  finished_at     INTEGER,                     -- NULL: ещё идёт
  current_pos     INTEGER NOT NULL DEFAULT 0 CHECK (current_pos >= 0),
  last_heartbeat_at INTEGER NOT NULL,
  session_hash    BLOB NOT NULL,               -- сессия, в которой начата; другая сессия → событие
  auto_score      REAL NOT NULL DEFAULT 0 CHECK (auto_score >= 0),
  manual_score    REAL NOT NULL DEFAULT 0 CHECK (manual_score >= 0),
  max_score       REAL NOT NULL CHECK (max_score >= 0),
  pending_manual  INTEGER NOT NULL DEFAULT 0 CHECK (pending_manual >= 0), -- непроверенных ответов
  -- сводка нарушений, обновляется вместе с вставкой событий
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

-- не больше одной незавершённой попытки на студента и назначение
CREATE UNIQUE INDEX attempts_one_active ON attempts(assignment_id, student_id)
  WHERE status = 'in_progress';
CREATE INDEX attempts_student ON attempts(student_id, started_at DESC);
CREATE INDEX attempts_assignment ON attempts(assignment_id, student_id);
-- очередь проверки и автозакрытие по сроку
CREATE INDEX attempts_pending ON attempts(assignment_id) WHERE pending_manual > 0;
CREATE INDEX attempts_deadline ON attempts(deadline_at) WHERE status = 'in_progress';

CREATE TABLE attempt_questions (
  attempt_id          INTEGER NOT NULL REFERENCES attempts(id) ON DELETE CASCADE,
  position            INTEGER NOT NULL CHECK (position >= 0),
  question_version_id INTEGER NOT NULL REFERENCES question_versions(id) ON DELETE RESTRICT,
  param_values        TEXT CHECK (param_values IS NULL OR json_valid(param_values)), -- сгенерированные числа
  option_order        TEXT CHECK (option_order IS NULL OR json_valid(option_order)), -- перестановка вариантов
  max_points          REAL NOT NULL CHECK (max_points > 0),
  image_sha256        BLOB,                    -- кэш отрисованной картинки; NULL: ещё не рисовали
  PRIMARY KEY (attempt_id, position)
) STRICT, WITHOUT ROWID;
CREATE INDEX attempt_questions_qv ON attempt_questions(question_version_id);

CREATE TABLE attempt_answers (
  attempt_id    INTEGER NOT NULL,
  position      INTEGER NOT NULL,
  answer        TEXT NOT NULL CHECK (json_valid(answer)), -- выбор, число, LaTeX, текст, media_id фото
  answered_at   INTEGER NOT NULL,
  grading       TEXT NOT NULL CHECK (grading IN ('auto','pending_manual','manual')),
  score         REAL CHECK (score IS NULL OR score >= 0), -- NULL: ждёт ручной проверки
  graded_by     INTEGER REFERENCES users(id) ON DELETE RESTRICT,
  graded_at     INTEGER,
  comment       TEXT,
  PRIMARY KEY (attempt_id, position),
  FOREIGN KEY (attempt_id, position) REFERENCES attempt_questions(attempt_id, position) ON DELETE CASCADE,
  CHECK ((grading = 'pending_manual') = (score IS NULL)),
  CHECK ((grading = 'manual') = (graded_by IS NOT NULL AND graded_at IS NOT NULL))
) STRICT, WITHOUT ROWID;
CREATE INDEX attempt_answers_pending ON attempt_answers(attempt_id) WHERE grading = 'pending_manual';
```

Ограничение «балл не больше максимума вопроса» проверяется в сервисе и триггером (`score <= (SELECT max_points ...)`).

```sql
CREATE TABLE attempt_events (
  id          INTEGER PRIMARY KEY,
  attempt_id  INTEGER NOT NULL REFERENCES attempts(id) ON DELETE CASCADE,
  kind        TEXT NOT NULL CHECK (kind IN (
                'fullscreen_exit','blur','tab_hidden','copy','paste','cut','select','contextmenu',
                'print','hotkey','printscreen','mouse_leave','devtools','watermark_tamper',
                'reload','resize','connection_lost','second_session','stale_answer','time_expired')),
  server_ts   INTEGER NOT NULL,
  client_ts   INTEGER,              -- NULL: событие записал сам сервер
  duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
  position    INTEGER,              -- на каком вопросе; NULL: вне вопроса
  detail      TEXT CHECK (detail IS NULL OR length(detail) <= 200)
) STRICT;
CREATE INDEX attempt_events_attempt ON attempt_events(attempt_id, server_ts);
```

Браузер копит события и отправляет пачкой вместе с пульсом (раз в 5 с) и сразу при важных (полноэкранный выход, второй вход). Сервер принимает не больше 200 событий на пульс и 5000 на попытку **[Д]**, чтобы изменённый клиент не забил базу. Вставка пачки и обновление счётчиков в `attempts` — одна транзакция.

### Итоги

```sql
-- Итог студента по назначению. Материализован: ведомость строится одним запросом без пересчёта попыток.
CREATE TABLE assignment_results (
  assignment_id    INTEGER NOT NULL REFERENCES assignments(id) ON DELETE CASCADE,
  student_id       INTEGER NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  counted_attempt_id INTEGER REFERENCES attempts(id) ON DELETE SET NULL, -- NULL: нет завершённых попыток
  score            REAL,              -- NULL вместе с counted_attempt_id
  attempts_count   INTEGER NOT NULL DEFAULT 0 CHECK (attempts_count >= 0),
  any_flagged      INTEGER NOT NULL DEFAULT 0 CHECK (any_flagged IN (0,1)),
  has_pending      INTEGER NOT NULL DEFAULT 0 CHECK (has_pending IN (0,1)),
  updated_at       INTEGER NOT NULL,
  PRIMARY KEY (assignment_id, student_id),
  CHECK ((counted_attempt_id IS NULL) = (score IS NULL))
) STRICT, WITHOUT ROWID;
CREATE INDEX assignment_results_student ON assignment_results(student_id);
```

Пересчёт строки — в той же транзакции, что сдача попытки или выставление ручного балла. Правило из `tests.scoring_rule`: `best` — максимальный балл среди попыток в статусах `submitted/expired/graded` (балл попытки с непроверенными ответами считается по уже проверенным, а `has_pending = 1`); `last` — последняя завершённая попытка.

### Уведомления (заготовка, v0.3)

```sql
CREATE TABLE user_contacts (
  user_id           INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  email             TEXT CHECK (email IS NULL OR email LIKE '%_@_%'),  -- NULL: не указана
  telegram_chat_id  INTEGER,                                          -- NULL: Telegram не привязан
  notify_email      INTEGER NOT NULL DEFAULT 1 CHECK (notify_email IN (0,1)),
  notify_telegram   INTEGER NOT NULL DEFAULT 1 CHECK (notify_telegram IN (0,1)),
  updated_at        INTEGER NOT NULL
) STRICT;

CREATE TABLE notification_outbox (
  id          INTEGER PRIMARY KEY,
  user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  channel     TEXT NOT NULL CHECK (channel IN ('email','telegram')),
  kind        TEXT NOT NULL CHECK (kind IN ('test_assigned','attempt_graded','grading_digest','password_reset')),
  payload     TEXT NOT NULL CHECK (json_valid(payload)),
  dedup_key   TEXT NOT NULL,            -- например 'attempt_graded:1234', защита от двойной отправки
  status      TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','sent','failed')),
  tries       INTEGER NOT NULL DEFAULT 0 CHECK (tries >= 0),
  next_try_at INTEGER NOT NULL,
  created_at  INTEGER NOT NULL,
  sent_at     INTEGER,
  UNIQUE (channel, dedup_key),
  CHECK ((status = 'sent') = (sent_at IS NOT NULL))
) STRICT;
CREATE INDEX outbox_due ON notification_outbox(next_try_at) WHERE status = 'pending';
```

Пока отправщика нет, сервер в эту таблицу не пишет (настройка `notifications.enabled = false`). Отправленные записи старше 90 дней удаляются **[Д]**.

### Аудит

```sql
CREATE TABLE audit_log (
  id          INTEGER PRIMARY KEY,
  actor_id    INTEGER REFERENCES users(id) ON DELETE RESTRICT, -- NULL: консольная команда
  action      TEXT NOT NULL CHECK (action IN (
                'user_create','user_import','password_reset','user_block','user_unblock',
                'department_create','group_member_add','group_member_remove',
                'score_override','test_publish','login_failed_lockout')),
  target_user_id INTEGER REFERENCES users(id) ON DELETE RESTRICT,
  department_id  INTEGER REFERENCES departments(id) ON DELETE RESTRICT, -- для фильтра руководителя
  detail      TEXT CHECK (detail IS NULL OR json_valid(detail)),     -- без паролей
  created_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX audit_dept_time ON audit_log(department_id, created_at DESC);
CREATE INDEX audit_target ON audit_log(target_user_id, created_at DESC);
```

Журнал только пополняется: триггеры запрещают `UPDATE` и `DELETE`.

## Основные запросы и какой индекс их обслуживает

| Запрос | Индекс |
|---|---|
| Вход по логину | `users.login` UNIQUE |
| Проверка сессии на каждом запросе | `sessions` PK |
| Список тестов студента: назначения его групп, открытые сейчас | `group_students_student` → `assignments_group` |
| «Преподаватель ли X группы G» | `group_teachers` PK |
| Текущая попытка студента | `attempts_one_active` |
| Сохранение ответа, текущий вопрос | PK `attempt_questions`, `attempt_answers` |
| Пульс + события | PK `attempts`, вставка в `attempt_events` |
| Ведомость «группа × тест» | `assignment_results` PK по `assignment_id` + `group_students` |
| Журнал событий попытки | `attempt_events_attempt` |
| Очередь проверки | `attempts_pending`, `attempt_answers_pending` |
| Автозакрытие просроченных попыток (фон, раз в 10 с) | `attempts_deadline` |
| Кафедральный банк по предмету/теме | `questions_dept_bank` |
| Результаты кафедры для руководителя | `tests_dept` → `assignments_test` → `assignment_results` |

Списки (студенты, вопросы, попытки, журнал) отдаются страницами по 50 с курсором по `id`, без `OFFSET`.

## Объёмы через 3 года (оценка)

200 студентов × 30 тестов в год × 5 попыток × 20 вопросов = 600 тыс. строк ответов в год; событий в среднем 30 на попытку = 900 тыс. в год. За 3 года около 5 млн строк и 1–2 ГБ вместе с картинками. Для SQLite это нормальный размер; все горячие запросы идут по индексам.

## Миграции

Файлы `migrations/NNNN_name.sql`, применяются при старте сервера внутри транзакции (`sqlx migrate` или свой учёт в таблице `schema_migrations`). Перед каждой миграцией делается копия базы. Таблицы, где нужно поменять `CHECK`, в SQLite пересоздаются (`CREATE new` → `INSERT SELECT` → `DROP` → `RENAME`), поэтому миграции проверяются на копии рабочей базы.
