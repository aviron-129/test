app-name = Онлайн-тестирование МИСИС
app-subtitle = Заочное отделение · онлайн-тестирование
nav-label = Разделы
lang-label = Язык интерфейса
logout = Выйти

## Роли
role-admin = администратор
role-head = руководитель кафедры
role-teacher = преподаватель
role-student = студент
roles-admin = Администраторы
roles-head = Руководители
roles-teacher = Преподаватели
roles-student = Студенты
filter-all = Все

## Разделы
nav-departments = Кафедры
nav-users = Пользователи
nav-audit = Журнал
nav-department = Кафедра
nav-groups = Группы
nav-people = Люди кафедры
nav-students = Мои студенты
nav-tests = Мои тесты

## Числа
count-students = { $n ->
    [one] { $n } студент
    [few] { $n } студента
   *[many] { $n } студентов
}
count-teachers = { $n ->
    [one] { $n } преподаватель
    [few] { $n } преподавателя
   *[many] { $n } преподавателей
}
count-groups = { $n ->
    [one] { $n } группа
    [few] { $n } группы
   *[many] { $n } групп
}
count-departments = { $n ->
    [one] { $n } кафедра
    [few] { $n } кафедры
   *[many] { $n } кафедр
}

## Вход
login-title = Вход
login-label = Логин
password-label = Пароль
show = Показать
hide = Скрыть
login-submit = Войти
login-forgot = Логин и пароль выдаёт преподаватель. Если забыли пароль, обратитесь к нему или на кафедру.
login-error = Неверный логин или пароль. Проверьте раскладку клавиатуры и Caps Lock. Логины пишутся латиницей.
login-error-empty = Введите логин и пароль.
login-error-locked = Слишком много неудачных попыток. Вход с этим логином приостановлен на 15 минут, потом попробуйте снова.
login-error-blocked = Учётная запись заблокирована. Чтобы её разблокировать, обратитесь к преподавателю или на кафедру.
rules-title = Перед началом теста
rule-1 = Тест открывается на весь экран. Выход из него, переключение окна и вкладки записываются в журнал.
rule-2 = Копирование, вставка и печать отключены.
rule-3 = На каждом вопросе стоят ваше ФИО и номер попытки. Фото экрана покажет, чья это попытка.
rule-4 = Время считает сервер, поэтому перезагрузка страницы таймер не останавливает.

## Пароль
password-title = Сменить пароль
password-title-forced = Придумайте свой пароль
password-forced-lead = Вы вошли по временному паролю. Его видел тот, кто выдал, поэтому замените его на свой. После этого откроется кабинет.
password-old = Текущий пароль
password-old-temp = Временный пароль
password-new = Новый пароль
password-new-hint = Не короче 8 знаков и без логина внутри. Удобно взять три-четыре слова через дефис.
password-repeat = Новый пароль ещё раз
password-submit = Сохранить пароль
password-changed = Пароль сохранён. Сессии на других устройствах закрыты.
password-error-old = Текущий пароль не подошёл. Введите его ещё раз.
password-error-repeat = Пароли не совпали. Введите новый пароль дважды одинаково.
password-error-same = Новый пароль совпадает с текущим. Придумайте другой.
err-password-short = Новый пароль короче 8 знаков. Добавьте ещё слово или цифры.
err-password-long = Новый пароль длиннее 128 знаков. Сократите его.
err-password-login = Новый пароль содержит логин. Уберите логин из пароля.
cancel = Отменить

## Временный пароль после создания или сброса
new-password-for = Выдан временный пароль: { $name }
new-password-hint = Передайте его лично. Второй раз пароль не покажется, а при входе система попросит заменить его своим.
copy = Скопировать
copied = Скопировано
create-and-issue = Создать и выдать пароль
login-auto-hint = Логин система соберёт из фамилии и инициала.
fio-placeholder = Фамилия Имя Отчество

## Профиль
profile-title = Профиль
profile-role = Роль
profile-department = Кафедра
profile-lang = Язык интерфейса
profile-name-hint = ФИО исправляет тот, кто создал учётную запись.

## Таблицы
col-name = ФИО
col-role = Роль
col-place = Кафедра или группа
col-last-login = Последний вход
col-actions = Действия
col-department = Кафедра
col-heads = Руководители
col-teachers = Преподавателей
col-students = Студентов
col-groups = Групп
col-group = Группа
col-owner = Создатель группы
col-time = Время
col-actor = Кто
col-action = Действие
col-target = Над кем
col-detail = Подробности
status-blocked = вход закрыт
next-page = Следующие 50
save = Сохранить
saved = Изменения сохранены.
optional = (необязательно)

## Действия над пользователями
reset-password = Сбросить пароль
block = Заблокировать
unblock = Разблокировать
user-blocked = { $name }: учётная запись заблокирована, открытые сессии закрыты.
user-unblocked = { $name }: учётная запись разблокирована.
reset-rule = Пароль сбрасывает тот, кто выше по цепочке: студенту его преподаватель, кафедра или администратор; преподавателю кафедра или администратор; руководителю кафедры администратор.
reset-rule-head = Руководитель кафедры сбрасывает пароль своим преподавателям и их студентам. Свой пароль руководителю сбрасывает администратор.

## Кафедры
departments-title = Кафедры
departments-empty = Кафедр пока нет
departments-empty-hint = Создайте первую кафедру формой ниже. Вместе с ней появится логин руководителя.
department-new = Новая кафедра
department-name-ru = Название по-русски
department-name-uz = Название по-узбекски
department-name-en = Название по-английски
department-code = Сокращение
department-code-hint = Буквы и цифры, до 16 знаков, например ВМ.
department-head-fio = ФИО руководителя
department-create = Создать кафедру и логин руководителя
department-rename = Переименовать кафедру
no-heads = Руководителя нет
err-dept-code = Укажите сокращение: буквы и цифры, до 16 знаков.
err-dept-code-taken = Такое сокращение уже есть у другой кафедры. Выберите другое.
err-dept-name = Укажите название кафедры по-русски, до 200 знаков.
err-fio = Введите фамилию и имя через пробел, отчество по желанию.
heads-title = Руководители кафедры
heads-hint = Руководителей кафедры добавляет администратор.
head-new-fio = ФИО ещё одного руководителя
teachers-title = Преподаватели
teacher-new-fio = ФИО нового преподавателя
teachers-empty = На кафедре пока нет преподавателей
dept-groups-title = Группы кафедры
dept-groups-empty = Групп пока нет. Их создают преподаватели.

## Группы
groups-title = Мои группы
groups-empty = У вас пока нет групп
groups-empty-hint = Создайте группу, затем добавьте в неё студентов.
groups-others = Другие группы кафедры
group-new-name = Название новой группы
group-create = Создать группу
group-teachers = Преподаватели группы
group-owner = создатель
group-empty = В группе пока нет студентов
group-empty-hint = Добавьте студента формой выше. Логин и пароль появятся сразу.
err-group-name = Введите название группы, до 64 знаков.
err-group-taken = Группа с таким названием у вас уже есть.
students-title = Студенты
student-new-fio = ФИО нового студента
student-login-hint = Логин система соберёт из фамилии, инициала и названия группы.
remove-from-group = Убрать из группы
member-added = { $name } теперь в группе.
member-removed = { $name } больше не в группе. Учётная запись и результаты сохранены.
add-existing-student = Добавить студента, который уже есть в системе
add-existing-hint = Студент должен быть с той же кафедры.
add-to-group = Добавить в группу
add-teacher = Добавить коллегу в группу
teacher-login = Логин преподавателя
add-teacher-hint = Коллега получит доступ к группе и сможет сбрасывать пароли её студентам.
err-student-not-found = Студента с таким логином на этой кафедре нет. Проверьте логин.
err-teacher-not-found = Преподавателя с таким логином на этой кафедре нет. Проверьте логин.

## Поиск людей
users-title-admin = Все пользователи
users-title-head = Преподаватели и студенты кафедры
users-title-teacher = Мои студенты
search-label = Поиск по ФИО или логину
search-placeholder = например, karimov или Каримов
search-submit = Найти
search-reset = Сбросить поиск
users-empty = Здесь пока никого нет
users-empty-query = По запросу «{ $q }» никого нет
users-empty-query-hint = Ищем по ФИО и логину. Логины пишутся латиницей: karimov, а не каримов.

## Студент
tests-title = Мои тесты
tests-empty = Назначенных тестов пока нет
tests-empty-hint = Когда преподаватель назначит тест вашей группе, он появится здесь.
tests-groups = Ваши группы

## Журнал аудита
audit-title = Журнал действий
audit-empty = Записей пока нет
audit-console = консоль сервера
audit-user-create = Создание учётной записи
audit-user-import = Импорт студентов
audit-password-reset = Сброс пароля
audit-user-block = Блокировка
audit-user-unblock = Разблокировка
audit-department-create = Создание кафедры
audit-department-update = Переименование кафедры
audit-group-create = Создание группы
audit-group-member-add = Добавление в группу
audit-group-member-remove = Удаление из группы
audit-score-override = Изменение балла
audit-test-publish = Публикация теста
audit-login-failed-lockout = Вход приостановлен после 10 неудач

## Предметы и темы
nav-subjects = Предметы
subjects-title = Предметы кафедры
dept-subjects-link = Предметы и темы кафедры
to-department = к кафедре
subject-new = Новый предмет
subject-name-ru = Название по-русски
subject-name-uz = Название по-узбекски
subject-name-en = Название по-английски
subject-placeholder = Высшая математика
create = Создать
add = Добавить
delete = Удалить
subjects-empty = Предметов пока нет
subjects-empty-hint-edit = Создайте предмет, затем добавьте в него темы. Вопросы и тесты привязываются к предмету.
subjects-empty-hint = Предметы создаёт руководитель кафедры.
count-topics = { $n ->
    [one] { $n } тема
    [few] { $n } темы
   *[many] { $n } тем
}
subjects-archived = { $n ->
    [one] { $n } предмет в архиве
    [few] { $n } предмета в архиве
   *[many] { $n } предметов в архиве
}
status-archived = в архиве
topics-title = Темы
topics-hint = Тест может брать случайные вопросы из темы, например 5 вопросов из темы 3. Порядок тем такой же, как в курсе.
topic-new = Новая тема
topic-name = Название темы
topic-placeholder = Пределы и непрерывность
topics-empty = Тем пока нет
move-up = Выше
move-down = Ниже
subject-edit = Переименовать предмет
subject-archive = Убрать в архив
subject-archive-hint = Предмет из архива не предлагается для новых тестов. Старые тесты и вопросы остаются.
subject-restore = Вернуть из архива
subject-created = Предмет «{ $name }» создан. Добавьте в него темы.
subject-archived = Предмет убран в архив.
subject-restored = Предмет возвращён из архива.
topic-deleted = Тема «{ $name }» удалена.
err-subject-name = Название предмета: от 1 до 200 знаков. Переводы можно не заполнять.
err-subject-taken = На кафедре уже есть предмет с таким названием.
err-topic-name = Название темы: от 1 до 200 знаков.
err-topic-taken = В этом предмете уже есть тема с таким названием.

## Импорт студентов
imp-link = Импорт из Excel или CSV
imp-title = Импорт студентов
imp-file = Файл со списком студентов
imp-file-hint = Excel (xlsx, xls), OpenDocument (ods) или CSV. До { $mb } МБ и { $rows } строк.
imp-upload = Загрузить и сопоставить колонки
imp-how-title = Как это работает
imp-how-1 = Подойдёт любая таблица: с шапкой или без, с лишними колонками, в любом порядке.
imp-how-2 = На следующем шаге укажите, что лежит в каждой колонке. Система угадает сама, проверьте.
imp-how-3 = Перед созданием покажем все строки и ошибки. После создания скачайте файл с логинами и паролями.
imp-template-text = Можно заполнить готовый шаблон, но он необязателен.
imp-template-link = Скачать шаблон
imp-other-file = загрузить другой файл
imp-sheet = Лист
imp-delim = Разделитель
imp-delim-semicolon = Точка с запятой
imp-delim-comma = Запятая
imp-delim-tab = Табуляция
imp-enc = Кодировка
imp-start = Данные начинаются со строки
imp-default-group = Группа для строк без группы
imp-no-default-group = Не выбрана
imp-default-group-hint = Если в файле есть колонка «Группа», берётся она. Групп, которых у вас нет, создадим.
imp-existing = Если студент с таким ФИО уже есть в ваших группах
imp-existing-add = Добавить существующего
imp-existing-new = Создать нового
imp-columns = Колонки
imp-columns-guessed = Колонки угаданы по заголовкам и содержимому. Если ошиблись, выберите вручную над каждой колонкой.
imp-columns-hint = Над каждой колонкой выберите, что в ней лежит.
imp-line = Строка
imp-column-n = Колонка { $n }
imp-field-skip = Не использовать
imp-field-fio = ФИО одной строкой
imp-field-last = Фамилия
imp-field-first = Имя
imp-field-middle = Отчество
imp-field-group = Группа
imp-field-login = Логин
imp-apply = Применить
imp-preview = Что будет сделано
imp-sum-create = { $n ->
    [one] { $n } студент будет создан
    [few] { $n } студента будут созданы
   *[many] { $n } студентов будут созданы
}
imp-sum-existing = { $n ->
    [one] { $n } уже есть и будет добавлен в группу
    [few] { $n } уже есть и будут добавлены в группу
   *[many] { $n } уже есть и будут добавлены в группу
}
imp-sum-already = { $n ->
    [one] { $n } уже в группе
    [few] { $n } уже в группе
   *[many] { $n } уже в группе
}
imp-sum-error = { $n ->
    [one] { $n } строка с ошибкой
    [few] { $n } строки с ошибками
   *[many] { $n } строк с ошибками
}
imp-new-groups = Будут созданы группы
imp-truncated = { $n ->
    [one] В файле больше { $n } строки. Взяты первые { $n }, остальные загрузите вторым файлом.
   *[other] В файле больше { $n } строк. Взяты первые { $n }, остальные загрузите вторым файлом.
}
imp-commit = { $n ->
    [one] Создать и добавить { $n } студента
   *[other] Создать и добавить { $n } студентов
}
imp-errors-skipped = Строки с ошибками будут пропущены. Исправьте файл и загрузите их отдельно.
imp-no-rows = В файле не нашлось строк со студентами
imp-no-rows-hint = Проверьте, с какой строки начинаются данные и какая колонка содержит ФИО.
imp-col-result = Что будет
imp-col-note = Примечание
imp-group-new = новая
imp-will-create = Будет создан
imp-login-auto = по ФИО
imp-will-add-existing = Уже есть, добавим в группу
imp-already-in = Уже в группе
imp-err-too-big = Файл больше 2 МБ. Разделите список на несколько файлов.
imp-err-unreadable = Файл не читается. Сохраните его в Excel как xlsx или CSV и загрузите снова.
imp-err-empty = Файл пустой.
imp-err-fio = Нет фамилии или имени
imp-err-fio-long = Фамилия, имя или отчество длиннее 64 знаков
imp-err-group-long = Название группы длиннее 64 знаков
imp-err-login = Логин: латиница, цифры, точка, дефис, от 3 до 64 знаков
imp-err-login-taken = Логин уже занят
imp-err-login-dup = Логин повторяется в файле
imp-err-dup = Повтор: этот студент уже есть выше в файле
imp-err-no-group = Не указана группа
imp-err-group-archived = Группа с таким названием в архиве
imp-done-title = Студенты добавлены
imp-done-created = { $n ->
    [one] Создан { $n } студент
    [few] Создано { $n } студента
   *[many] Создано { $n } студентов
}
imp-done-added = { $n ->
    [one] { $n } добавлен из уже существующих
   *[other] { $n } добавлены из уже существующих
}
imp-done-groups = { $n ->
    [one] создана { $n } группа
    [few] создано { $n } группы
   *[many] создано { $n } групп
}
imp-done-skipped = { $n ->
    [one] { $n } строка пропущена из-за ошибок
    [few] { $n } строки пропущены из-за ошибок
   *[many] { $n } строк пропущено из-за ошибок
}
imp-done-passwords = Пароли показаны только сейчас
imp-download = Скачать логины и пароли (xlsx)
imp-done-hint = Файл можно скачать в течение 15 минут, потом он удаляется. В базе пароли не хранятся: если файл потеряется, пароли придётся сбросить.
imp-note-existing = уже был, пароль прежний
imp-to-groups = К группам
