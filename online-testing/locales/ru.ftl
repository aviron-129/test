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
