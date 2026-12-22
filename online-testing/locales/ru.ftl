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
student-add-title = Добавить студента вручную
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

## Банк вопросов
nav-bank = Банк вопросов
bank-title = Банк вопросов
bank-mine = Мои
bank-dept = Кафедра
bank-empty = Вопросов пока нет
bank-empty-hint = Создайте вопрос. В банк кафедры он попадёт, только когда вы его туда отправите.
bank-dept-empty = В банке кафедры пусто
bank-dept-empty-hint = Сюда попадают вопросы, которые преподаватели кафедры отправили в общий банк.
q-new = Новый вопрос
q-edit = Изменить вопрос
q-title = Название
q-title-hint = Видно только преподавателям. Если не заполнить, возьмём начало условия.
q-subject = Предмет
q-topic = Тема
q-no-topic = Без темы
q-any = Любой
q-kind = Вид
q-points = Баллы
q-author = Автор
q-updated = Изменён
q-version = Версия
q-in-dept = в банке кафедры
q-show-archived = Показать архив
q-search-placeholder = Часть названия
q-limit-hit = Показаны первые 500 вопросов. Уточните фильтр.
q-kind-single = Один верный
q-kind-multiple = Несколько верных
q-kind-number = Число
q-kind-formula = Формула
q-kind-short_text = Короткий ответ
q-kind-matching = Соответствие
q-kind-ordering = Порядок
q-kind-open = Развёрнутый ответ
q-stem = Условие
q-markup-hint = Формула: $x^2$. Параметр: {"{"}m{"}"}, внутри формулы @m. Картинка: [img:номер]. График: [graph: x^2; sin(x) | x=-5..5].
q-add-image = Добавить картинку
q-params = Параметры
q-params-hint = У каждого студента свои числа из диапазона. Имя латиницей, например m или v0.
q-param-name = Имя
q-param-min = От
q-param-max = До
q-param-step = Шаг
q-param-range = Диапазон
q-param-now = Сейчас
q-options = Варианты ответа
q-options-hint-single = Отметьте один верный вариант. Пустые строки не сохраняются.
q-options-hint-multiple = Отметьте все верные варианты. Пустые строки не сохраняются.
q-options-hint-ordering = Запишите шаги в правильном порядке. Студент увидит их перемешанными.
q-option-n = Вариант { $n }
q-correct = верный
q-partial = Частичный балл за частично верный ответ
q-pairs = Пары
q-pairs-hint = Слева понятие, справа то, что ему соответствует. Правый столбец студент увидит перемешанным.
q-left = Слева
q-right = Справа
q-extra = Лишние варианты справа
q-answer-number = Верный ответ
q-answer-number-hint = Число или выражение с параметрами, например m*9,8.
q-tol-abs = Допуск ±
q-tol-rel = Допуск, %
q-answer-formula = Верная формула
q-answer-formula-hint = Например 2*x или sin(x)^2. Ответ студента сравним по значениям.
q-formula-vars = Переменные
q-accepted = Верные ответы
q-accepted-hint = По одному на строку. Регистр и лишние пробелы не важны.
q-criteria = Критерии проверки
q-criteria-hint = Видны только проверяющему.
q-allow-photo = Можно приложить фото решения
q-version-note = Этот вопрос уже был в попытках студентов. После сохранения появится новая версия, старые попытки останутся как были.
q-no-subjects = На кафедре нет предметов
q-no-subjects-hint = Сначала руководитель кафедры добавляет предмет, потом в нём можно писать вопросы.
q-preview = Как увидит студент
q-other-values = Другие значения
q-tex-off = Формулы показаны исходным текстом: на сервере не найден MathJax.
q-answer = Ответ
q-order-right = Верный порядок
q-order-as-shown = как в списке выше
q-no-answer = не задан
q-copy = Копия в мои
q-publish = В банк кафедры
q-unpublish = Убрать из банка кафедры
q-archive = В архив
q-restore = Вернуть из архива
q-archive-hint = Вопрос из архива не попадёт в новые тесты. Удалить вопрос нельзя: на него могут ссылаться попытки.
q-published = Вопрос в банке кафедры
q-unpublished = Вопрос снова только ваш
q-archived = Вопрос в архиве
q-restored = Вопрос вернулся из архива
q-copied = Копия создана, она ваша
q-err-kind = Неизвестный вид вопроса
q-err-title = Название от 1 до 200 знаков
q-err-subject = Выберите предмет своей кафедры
q-err-topic = Тема не из этого предмета
q-err-stem = Напишите условие
q-err-too-long = Слишком длинный текст
q-err-points = Баллы: число больше 0 и не больше 100
q-err-params-many = Не больше 10 параметров
q-err-param-name = Имя параметра: латинская буква, затем буквы или цифры, без повторов. Нельзя pi, e, x.
q-err-param-range = У параметра «от» не больше «до», шаг больше 0
q-err-var = В тексте параметр, которого нет в списке
q-err-option-empty = Пустой вариант ответа
q-err-options-many = Не больше 20 вариантов
q-err-options-few = Нужно хотя бы два варианта
q-err-shape = Поля не подходят к виду вопроса
q-err-correct = Отметьте верные варианты
q-err-correct-one = Отметьте ровно один верный вариант
q-err-pairs = В каждой паре заполните обе стороны, нужно хотя бы две пары
q-err-tolerance = Допуск не может быть отрицательным
q-err-answer-var = В ответе неизвестная переменная или параметр
q-err-answer-nan = Ответ не вычисляется при некоторых значениях параметров
q-err-formula-vars = Укажите переменные формулы латиницей, например x
q-err-accepted = Укажите хотя бы один верный ответ
q-err-tex-open = Формула не закрыта знаком $
q-err-tex-empty = Пустая формула $ $
q-err-img = Картинка не найдена. Загрузите её кнопкой «Добавить картинку».
q-err-img-type = Нужна картинка PNG, JPEG или WebP
q-err-img-big = Картинка больше 5 МБ
q-err-graph = График записан неверно. Пример: [graph: x^2 | x=-5..5]
q-err-graph-fn = Функция графика не читается
q-err-graph-range = Диапазон графика: сначала меньшее, например x=-5..5
q-err-graph-point = Точка графика записывается как (1; 2)
expr-err-empty = Пустое выражение
expr-err-paren = Не хватает скобки
expr-err-end = Выражение оборвано
expr-err-char = Непонятный знак в выражении
expr-err-deep = Слишком много вложенных скобок
expr-err-long = Слишком длинное выражение
expr-err-number = Неверно записано число

## Тесты
tests-none = Здесь пока пусто
test-status-draft = Черновики
test-status-published = Опубликованные
test-badge-draft = Черновик
test-badge-published = Опубликован
test-badge-archived = В архиве
test-status-archived = Архив
test-new = Новый тест
test-title-placeholder = Например, Контрольная № 1
test-create = Создать
test-title = Название
test-max = Максимум баллов
test-assigned = Назначен группам
test-settings = Настройки теста
test-limit = Время, мин
test-limit-hint = Пусто — без ограничения.
test-rule = Итог по тесту
test-rule-best = лучшая попытка
test-rule-last = последняя попытка
test-flag-focus = Подсветить после уходов из окна
test-flag-away = …или секунд вне окна
test-allow-mobile = Можно сдавать с телефона и планшета
test-items = Вопросы теста
test-item = Вопрос
test-items-empty = В тесте пока нет вопросов
test-items-empty-hint = Добавьте вопросы из банка или раздел «N случайных из темы».
test-pool-line = { $n } случайных из темы
test-add-question = Вопрос из банка
test-pick-question = Выберите вопрос
test-add-pool = Случайные вопросы из темы
test-pool-count = Сколько
test-pool-points = Баллов за каждый
test-pool-hint = В скобках — сколько вопросов в теме сейчас (ваши и из банка кафедры). Каждый студент получит свой набор.
test-publish = Опубликовать
test-publish-hint = После публикации вопросы теста не меняются: для правки делается копия. Назначить группам можно только опубликованный тест.
test-frozen-hint = Вопросы опубликованного теста не меняются. Чтобы поправить, сделайте копию.
test-copy = Сделать копию
test-delete = Удалить черновик
test-assignments = Назначения
test-opens = Открыт с
test-closes = Открыт до
test-now = сразу
test-always = без срока
test-done = Сдано попыток
test-closed = закрыто
test-close = Закрыть
test-assign = Назначить
test-assign-hint = Сроки необязательны: без них тест открыт сразу и всегда. Закрыть можно в любой момент.
test-no-groups = У вас нет групп на этой кафедре: назначать некому.
test-back = К тесту
test-item-added = Вопрос добавлен
test-published = Тест опубликован, теперь его можно назначить группам
test-copied = Копия создана, это черновик
test-deleted = Черновик удалён
test-archived = Тест в архиве, назначения закрыты
test-assign-ok = Тест назначен группе
test-assignment-closed = Назначение закрыто, начатые попытки сданы
test-err-title = Название от 1 до 200 знаков
test-err-limit = Проверьте время и пороги: целые числа, время от 1 до 1440 минут
test-err-archived = Тест в архиве
test-err-published = Тест опубликован, вопросы не меняются. Сделайте копию.
test-err-question = Выберите вопрос этого предмета
test-err-dup = Этот вопрос уже есть в тесте
test-err-many = Не больше 200 строк в тесте
test-err-pool-form = Выберите тему и число вопросов от 1 до 100
test-err-empty = В тесте нет вопросов
test-err-pool = В одной из тем не хватает вопросов на столько случайных
test-err-not-published = Сначала опубликуйте тест
test-err-dates = Проверьте даты: «до» позже, чем «с»
test-err-assigned = Тест уже назначен этой группе

## Попытки (преподаватель)
att-none = Попыток пока нет
att-status = Состояние
att-score = Баллы
att-device = Устройство
att-violations = Нарушения
att-started = Начата
att-finished = Завершена
att-viol-line = уходов из окна { $f }, вне окна { $s } с
att-viol-line2 = запрещённых действий { $b }, выходов из полноэкранного { $x }
att-pending = { $n ->
    [one] { $n } ждёт проверки
    [few] { $n } ждут проверки
   *[many] { $n } ждут проверки
}
att-st-in_progress = идёт
att-st-submitted = сдана
att-st-expired = время вышло
att-st-graded = проверена
dev-desktop = компьютер
dev-phone = телефон
dev-tablet = планшет
att-back = К списку попыток
att-answers = Ответы
att-given = Ответ
att-key = Верно
att-log = Журнал попытки
att-at = От начала
att-event = Событие
att-q = Вопрос
att-duration = Длительность
att-detail = Подробности
ev-start = начало попытки
ev-submit = сдана
ev-time_expired = время вышло
ev-reload = страница открыта снова
ev-blur = уход из окна
ev-tab_hidden = вкладка скрыта
ev-fullscreen_exit = выход из полноэкранного режима
ev-copy = копирование
ev-paste = вставка
ev-cut = вырезание
ev-select = выделение текста
ev-contextmenu = правая кнопка мыши
ev-print = печать
ev-hotkey = запрещённая клавиша
ev-printscreen = снимок экрана (PrintScreen)
ev-mouse_leave = курсор за окном
ev-devtools = похоже, открыты инструменты разработчика
ev-watermark_tamper = водяной знак изменён или удалён
ev-resize = изменён размер окна
ev-connection_lost = нет связи
ev-second_session = вход с другого устройства или браузера
ev-stale_answer = ответ не на текущий вопрос
ev-drag = перетаскивание

## Студент
my-open = Можно сдавать
my-upcoming = Скоро откроются
my-past = Закрытые
my-limit = { $m } мин
my-until = до
my-from = с
my-start = Начать
my-continue = Продолжить
my-again = Пройти ещё раз
my-pending = ждёт проверки
my-attempts = { $n ->
    [one] { $n } попытка
    [few] { $n } попытки
   *[many] { $n } попыток
}
take-time = Время
take-no-limit = без ограничения
take-until = Сдать до
take-counted = В итог идёт
take-rules = Перед началом
take-rule-1 = Тест откроется на весь экран. Вопросы идут по одному, вернуться к прошлому нельзя.
take-rule-2 = Ответ сохраняется на сервере сразу. Если пропадёт сеть или вы перезагрузите страницу, ответы и таймер не потеряются.
take-rule-3 = Уход из окна, копирование, снимки экрана и выход из полноэкранного режима записываются в журнал. Тест при этом не прерывается, решение принимает преподаватель.
take-rule-4 = У каждого свои числа и порядок вариантов.
take-rule-honest = Защита не мешает сфотографировать экран телефоном, но на каждой картинке ваши ФИО.
take-closed = Тест сейчас закрыт.
take-history = Мои попытки
take-err-closed = Тест сейчас закрыт
take-err-mobile = Этот тест можно сдавать только с компьютера
take-err-answer = Ответ не подходит к вопросу
take-err-long = Слишком длинный ответ
take-err-stale = Этот вопрос уже пройден. Показываем текущий.
take-time-left = Осталось времени
take-img-alt = Вопрос теста
take-answer = Ответить
take-submit = Сдать работу
take-done = Ответы на все вопросы приняты. Нажмите «Сдать работу».
take-skip = Ответ пустой. Нажмите ещё раз, чтобы пропустить вопрос.
take-nan = Это не число
take-offline = Нет связи
take-online = Связь есть
take-retry = Нет связи. Ответ сохранён здесь и уйдёт, как только связь вернётся.
take-fs-start = Тест откроется на весь экран. Время уже идёт.
take-fs-button = Открыть тест
take-fs-back = Вы вышли из полноэкранного режима. Это записано в журнал.
take-dim = Вернитесь в окно теста
take-q = Вопрос {"{"}n{"}"} из {"{"}total{"}"}
take-points = баллов: {"{"}p{"}"}
take-h-single = Выберите один вариант.
take-h-multiple = Выберите все верные варианты.
take-h-ordering = Нажимайте буквы в правильном порядке.
take-h-matching = Для каждого номера выберите букву.
take-h-number = Введите число. Дробную часть можно отделять запятой.
take-h-formula = Введите формулу, например 2*x + sin(x)^2. Ниже видно, как её понял сервер.
take-h-short = Введите короткий ответ.
take-h-open = Напишите ответ. Его проверит преподаватель.
take-reset = Сначала
take-photo = Приложить фото решения
take-photo-ok = Фото приложено
take-none = —
take-left = Соотнесите:
take-right = Варианты:
res-attempt = попытка { $n }
res-submitted = Работа сдана.
res-expired = Время вышло, работа сдана автоматически.
res-answered = Ответов: { $a } из { $n }.
res-pending = { $n ->
    [one] { $n } ответ ждёт проверки преподавателем, балл может вырасти.
    [few] { $n } ответа ждут проверки преподавателем, балл может вырасти.
   *[many] { $n } ответов ждут проверки преподавателем, балл может вырасти.
}
res-review-later = Разбор с правильными ответами откроется после проверки.
res-to-test = К тесту

## Гостевой режим
guest-enter = Войти гостем
guest-enter-hint = Без пароля. Можно посмотреть все роли и пройти тест на вымышленных данных.
guest-title = Гостевой режим
guest-lead = Все люди, группы и результаты здесь вымышленные. Тесты можно проходить сколько угодно раз. Остальные изменения не сохраняются, а ваши попытки удалятся после выхода.
guest-bar = Гостевой режим. Смотреть как:
guest-as-admin = Администратор
guest-as-head = Руководитель
guest-as-teacher = Преподаватель
guest-as-student = Студент
guest-all = Все тесты и люди
guest-tests = Все тесты
guest-test = Тест
guest-questions = Вопросов
guest-actions = Действия
guest-see-questions = Вопросы
guest-take = Пройти
guest-people = Кафедры и преподаватели
guest-people-hint = Нажмите на имя, чтобы увидеть систему от лица этого человека.
guest-readonly = В гостевом режиме изменения отключены. Можно всё смотреть и проходить тесты.
guest-err-attempts = Гость может начать не больше 50 попыток. Выйдите и войдите гостем снова.
