app-name = MISIS online testing
app-subtitle = Distance learning department · online testing
nav-label = Sections
lang-label = Interface language
logout = Sign out

## Roles
role-admin = administrator
role-head = head of department
role-teacher = teacher
role-student = student
roles-admin = Administrators
roles-head = Heads
roles-teacher = Teachers
roles-student = Students
filter-all = All

## Sections
nav-departments = Departments
nav-users = Users
nav-audit = Log
nav-department = Department
nav-groups = Groups
nav-people = Department people
nav-students = My students
nav-tests = My tests

## Numbers
count-students = { $n ->
    [one] { $n } student
   *[other] { $n } students
}
count-teachers = { $n ->
    [one] { $n } teacher
   *[other] { $n } teachers
}
count-groups = { $n ->
    [one] { $n } group
   *[other] { $n } groups
}
count-departments = { $n ->
    [one] { $n } department
   *[other] { $n } departments
}

## Sign in
login-title = Sign in
login-label = Login
password-label = Password
show = Show
hide = Hide
login-submit = Sign in
login-forgot = Your teacher issues your login and password. If you forgot the password, ask your teacher or the department.
login-error = Wrong login or password. Check the keyboard layout and Caps Lock. Logins use Latin letters.
login-error-empty = Enter your login and password.
login-error-locked = Too many failed attempts. Sign-in for this login is paused for 15 minutes, then try again.
login-error-blocked = This account is blocked. To unblock it, ask your teacher or the department.
rules-title = Before you start a test
rule-1 = The test opens full screen. Leaving it or switching to another window or tab is logged.
rule-2 = Copying, pasting and printing are turned off.
rule-3 = Your name and attempt number are on every question, so any photo of the screen shows whose attempt it is.
rule-4 = The server keeps time, so reloading the page does not stop the timer.

## Password
password-title = Change password
password-title-forced = Choose your own password
password-forced-lead = You signed in with a temporary password. The person who issued it has seen it, so replace it with your own. Your account opens after that.
password-old = Current password
password-old-temp = Temporary password
password-new = New password
password-new-hint = At least 8 characters, without your login inside. Three or four words joined by hyphens work well.
password-repeat = New password again
password-submit = Save password
password-changed = Password saved. Sessions on other devices are closed.
password-error-old = The current password did not match. Enter it again.
password-error-repeat = The passwords do not match. Enter the same new password twice.
password-error-same = The new password is the same as the current one. Choose another.
err-password-short = The new password is shorter than 8 characters. Add a word or digits.
err-password-long = The new password is longer than 128 characters. Shorten it.
err-password-login = The new password contains your login. Remove the login from it.
cancel = Cancel

## Temporary password after create or reset
new-password-for = Temporary password issued: { $name }
new-password-hint = Hand it over in person. It will not be shown again, and at sign-in the system will ask to replace it.
copy = Copy
copied = Copied
create-and-issue = Create and issue password
login-auto-hint = The login is built from the surname and first initial.
fio-placeholder = Surname First name Patronymic

## Profile
profile-title = Profile
profile-role = Role
profile-department = Department
profile-lang = Interface language
profile-name-hint = Your name is corrected by whoever created your account.

## Tables
col-name = Full name
col-role = Role
col-place = Department or group
col-last-login = Last sign-in
col-actions = Actions
col-department = Department
col-heads = Heads
col-teachers = Teachers
col-students = Students
col-groups = Groups
col-group = Group
col-owner = Group creator
col-time = Time
col-actor = Who
col-action = Action
col-target = On whom
col-detail = Details
status-blocked = blocked
next-page = Next 50
save = Save
saved = Changes saved.
optional = (optional)

## Actions on users
reset-password = Reset password
block = Block
unblock = Unblock
user-blocked = { $name }: account blocked, open sessions closed.
user-unblocked = { $name }: account unblocked.
reset-rule = Passwords are reset by someone higher in the chain: a student's by their teacher, department or administrator; a teacher's by the department or administrator; a head's by the administrator.
reset-rule-head = The head of department resets passwords for the department's teachers and their students. The administrator resets the head's own password.

## Departments
departments-title = Departments
departments-empty = No departments yet
departments-empty-hint = Create the first department with the form below. Its head's login is created with it.
department-new = New department
department-name-ru = Name in Russian
department-name-uz = Name in Uzbek
department-name-en = Name in English
department-code = Short code
department-code-hint = Letters and digits, up to 16, for example HM.
department-head-fio = Head's full name
department-create = Create department and head's login
department-rename = Rename department
no-heads = No head
err-dept-code = Enter a short code: letters and digits, up to 16.
err-dept-code-taken = Another department already uses this code. Choose another.
err-dept-name = Enter the department name in Russian, up to 200 characters.
err-fio = Enter the surname and first name separated by a space; the patronymic is optional.
heads-title = Heads of department
heads-hint = Heads of department are added by the administrator.
head-new-fio = Full name of another head
teachers-title = Teachers
teacher-new-fio = New teacher's full name
teachers-empty = The department has no teachers yet
dept-groups-title = Department groups
dept-groups-empty = No groups yet. Teachers create them.

## Groups
groups-title = My groups
groups-empty = You have no groups yet
groups-empty-hint = Create a group, then add students to it.
groups-others = Other department groups
group-new-name = New group name
group-create = Create group
group-teachers = Group teachers
group-owner = creator
group-empty = The group has no students yet
group-empty-hint = Add a student with the form above. The login and password appear right away.
err-group-name = Enter a group name, up to 64 characters.
err-group-taken = You already have a group with this name.
students-title = Students
student-new-fio = New student's full name
student-login-hint = The login is built from the surname, initial and group name.
remove-from-group = Remove from group
member-added = { $name } is now in the group.
member-removed = { $name } is no longer in the group. The account and results are kept.
add-existing-student = Add a student who already has an account
add-existing-hint = The student must be from the same department.
add-to-group = Add to group
add-teacher = Add a colleague to the group
teacher-login = Teacher's login
add-teacher-hint = The colleague gets access to the group and can reset its students' passwords.
err-student-not-found = No student with this login in this department. Check the login.
err-teacher-not-found = No teacher with this login in this department. Check the login.

## People search
users-title-admin = All users
users-title-head = Department teachers and students
users-title-teacher = My students
search-label = Search by name or login
search-placeholder = for example, karimov or Каримов
search-submit = Search
search-reset = Clear search
users-empty = Nobody here yet
users-empty-query = Nobody found for “{ $q }”
users-empty-query-hint = We search names and logins. Logins use Latin letters: karimov, not каримов.

## Student
tests-title = My tests
tests-empty = No tests assigned yet
tests-empty-hint = When a teacher assigns a test to your group, it appears here.
tests-groups = Your groups

## Audit log
audit-title = Action log
audit-empty = No entries yet
audit-console = server console
audit-user-create = Account created
audit-user-import = Students imported
audit-password-reset = Password reset
audit-user-block = Blocked
audit-user-unblock = Unblocked
audit-department-create = Department created
audit-department-update = Department renamed
audit-group-create = Group created
audit-group-member-add = Added to group
audit-group-member-remove = Removed from group
audit-score-override = Score changed
audit-test-publish = Test published
audit-login-failed-lockout = Sign-in paused after 10 failures

## Subjects and topics
nav-subjects = Subjects
subjects-title = Department subjects
dept-subjects-link = Department subjects and topics
to-department = to the department
subject-new = New subject
subject-name-ru = Name in Russian
subject-name-uz = Name in Uzbek
subject-name-en = Name in English
subject-placeholder = Higher mathematics
create = Create
add = Add
delete = Delete
subjects-empty = No subjects yet
subjects-empty-hint-edit = Create a subject, then add topics to it. Questions and tests belong to a subject.
subjects-empty-hint = Subjects are created by the head of the department.
count-topics = { $n ->
    [one] { $n } topic
   *[other] { $n } topics
}
subjects-archived = { $n ->
    [one] { $n } archived subject
   *[other] { $n } archived subjects
}
status-archived = archived
topics-title = Topics
topics-hint = A test can draw random questions from a topic, for example 5 questions from topic 3. Keep topics in course order.
topic-new = New topic
topic-name = Topic name
topic-placeholder = Limits and continuity
topics-empty = No topics yet
move-up = Up
move-down = Down
subject-edit = Rename subject
subject-archive = Archive
subject-archive-hint = An archived subject is not offered for new tests. Existing tests and questions stay.
subject-restore = Restore from archive
subject-created = Subject “{ $name }” created. Now add its topics.
subject-archived = Subject archived.
subject-restored = Subject restored.
topic-deleted = Topic “{ $name }” deleted.
err-subject-name = Subject name: 1 to 200 characters. Translations are optional.
err-subject-taken = The department already has a subject with this name.
err-topic-name = Topic name: 1 to 200 characters.
err-topic-taken = This subject already has a topic with this name.

## Student import
imp-link = Import from Excel or CSV
imp-title = Import students
imp-file = File with the student list
imp-file-hint = Excel (xlsx, xls), OpenDocument (ods) or CSV. Up to { $mb } MB and { $rows } rows.
imp-upload = Upload and match columns
imp-how-title = How it works
imp-how-1 = Any table works: with or without a header row, with extra columns, in any order.
imp-how-2 = On the next step, say what each column holds. The system guesses it for you; check the guess.
imp-how-3 = Before anything is created you see every row and every error. Afterwards, download the file with logins and passwords.
imp-template-text = You can fill in a ready template, but it is optional.
imp-template-link = Download template
imp-other-file = upload another file
imp-sheet = Sheet
imp-delim = Separator
imp-delim-semicolon = Semicolon
imp-delim-comma = Comma
imp-delim-tab = Tab
imp-enc = Encoding
imp-start = Data starts at row
imp-default-group = Group for rows without one
imp-no-default-group = Not selected
imp-default-group-hint = If the file has a Group column, it wins. Groups you do not have yet will be created.
imp-existing = If a student with the same full name is already in your groups
imp-existing-add = Add the existing one
imp-existing-new = Create a new one
imp-columns = Columns
imp-columns-guessed = Columns were guessed from headers and content. If the guess is wrong, pick the right one above each column.
imp-columns-hint = Above each column, choose what it holds.
imp-line = Row
imp-column-n = Column { $n }
imp-field-skip = Do not use
imp-field-fio = Full name in one cell
imp-field-last = Last name
imp-field-first = First name
imp-field-middle = Middle name
imp-field-group = Group
imp-field-login = Login
imp-apply = Apply
imp-preview = What will happen
imp-sum-create = { $n ->
    [one] { $n } student will be created
   *[other] { $n } students will be created
}
imp-sum-existing = { $n ->
    [one] { $n } already exists and will be added to the group
   *[other] { $n } already exist and will be added to the group
}
imp-sum-already = { $n } already in the group
imp-sum-error = { $n ->
    [one] { $n } row with an error
   *[other] { $n } rows with errors
}
imp-new-groups = Groups to be created
imp-truncated = The file has more than { $n } rows. The first { $n } were taken; upload the rest as a second file.
imp-commit = { $n ->
    [one] Create and add { $n } student
   *[other] Create and add { $n } students
}
imp-errors-skipped = Rows with errors will be skipped. Fix the file and upload them separately.
imp-no-rows = No student rows found in the file
imp-no-rows-hint = Check which row the data starts at and which column holds the names.
imp-col-result = Result
imp-col-note = Note
imp-group-new = new
imp-will-create = Will be created
imp-login-auto = from name
imp-will-add-existing = Exists, will be added to the group
imp-already-in = Already in the group
imp-err-too-big = The file is larger than 2 MB. Split the list into several files.
imp-err-unreadable = The file cannot be read. Save it from Excel as xlsx or CSV and upload again.
imp-err-empty = The file is empty.
imp-err-fio = Last or first name is missing
imp-err-fio-long = A name part is longer than 64 characters
imp-err-group-long = Group name is longer than 64 characters
imp-err-login = Login: Latin letters, digits, dot, hyphen, 3 to 64 characters
imp-err-login-taken = Login is taken
imp-err-login-dup = Login repeats in the file
imp-err-dup = Duplicate: this student appears above in the file
imp-err-no-group = No group given
imp-err-group-archived = A group with this name is archived
imp-done-title = Students added
imp-done-created = { $n ->
    [one] { $n } student created
   *[other] { $n } students created
}
imp-done-added = { $n } added from existing accounts
imp-done-groups = { $n ->
    [one] { $n } group created
   *[other] { $n } groups created
}
imp-done-skipped = { $n ->
    [one] { $n } row skipped because of errors
   *[other] { $n } rows skipped because of errors
}
imp-done-passwords = Passwords are shown only now
imp-download = Download logins and passwords (xlsx)
imp-done-hint = The file can be downloaded for 15 minutes, then it is deleted. Passwords are not stored: if the file is lost, passwords have to be reset.
imp-note-existing = existing account, password unchanged
imp-to-groups = To groups
