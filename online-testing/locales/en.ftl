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
student-add-title = Add a student manually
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

## Question bank
nav-bank = Question bank
bank-title = Question bank
bank-mine = Mine
bank-dept = Department
bank-empty = No questions yet
bank-empty-hint = Create a question. It goes to the department bank only when you send it there.
bank-dept-empty = The department bank is empty
bank-dept-empty-hint = Questions that teachers of the department shared appear here.
q-new = New question
q-edit = Edit question
q-title = Title
q-title-hint = Visible to teachers only. If empty, the start of the question is used.
q-subject = Subject
q-topic = Topic
q-no-topic = No topic
q-any = Any
q-kind = Type
q-points = Points
q-author = Author
q-updated = Changed
q-version = Version
q-in-dept = in department bank
q-show-archived = Show archive
q-search-placeholder = Part of the title
q-limit-hit = Showing the first 500 questions. Narrow the filter.
q-kind-single = Single choice
q-kind-multiple = Multiple choice
q-kind-number = Number
q-kind-formula = Formula
q-kind-short_text = Short answer
q-kind-matching = Matching
q-kind-ordering = Ordering
q-kind-open = Open answer
q-stem = Question
q-markup-hint = Formula: $x^2$. Parameter: {"{"}m{"}"}, inside a formula @m. Image: [img:number]. Graph: [graph: x^2; sin(x) | x=-5..5].
q-add-image = Add image
q-params = Parameters
q-params-hint = Each student gets their own numbers from the range. Latin name, e.g. m or v0.
q-param-name = Name
q-param-min = From
q-param-max = To
q-param-step = Step
q-param-range = Range
q-param-now = Now
q-options = Answer options
q-options-hint-single = Mark one correct option. Empty lines are not saved.
q-options-hint-multiple = Mark all correct options. Empty lines are not saved.
q-options-hint-ordering = Write the steps in the correct order. Students see them shuffled.
q-option-n = Option { $n }
q-correct = correct
q-partial = Partial credit for a partly correct answer
q-pairs = Pairs
q-pairs-hint = A term on the left, its match on the right. Students see the right column shuffled.
q-left = Left
q-right = Right
q-extra = Extra options on the right
q-answer-number = Correct answer
q-answer-number-hint = A number or an expression with parameters, e.g. m*9.8.
q-tol-abs = Tolerance ±
q-tol-rel = Tolerance, %
q-answer-formula = Correct formula
q-answer-formula-hint = E.g. 2*x or sin(x)^2. The student's answer is compared by values.
q-formula-vars = Variables
q-accepted = Correct answers
q-accepted-hint = One per line. Case and extra spaces do not matter.
q-criteria = Grading criteria
q-criteria-hint = Visible to the grader only.
q-allow-photo = A photo of the solution may be attached
q-version-note = Students have already answered this question. Saving creates a new version; past attempts stay as they were.
q-no-subjects = The department has no subjects
q-no-subjects-hint = The head of department adds a subject first, then questions can be written in it.
q-preview = What the student sees
q-other-values = Other values
q-tex-off = Formulas are shown as source: MathJax was not found on the server.
q-answer = Answer
q-order-right = Correct order
q-order-as-shown = as listed above
q-no-answer = not set
q-copy = Copy to mine
q-publish = Share with department
q-unpublish = Remove from department bank
q-archive = Archive
q-restore = Restore
q-archive-hint = An archived question does not go into new tests. Questions cannot be deleted: attempts may refer to them.
q-published = The question is in the department bank
q-unpublished = The question is yours only again
q-archived = The question is archived
q-restored = The question is restored
q-copied = Copy created, it is yours
q-err-kind = Unknown question type
q-err-title = Title of 1 to 200 characters
q-err-subject = Choose a subject of your department
q-err-topic = The topic is not from this subject
q-err-stem = Write the question
q-err-too-long = The text is too long
q-err-points = Points: a number above 0 and at most 100
q-err-params-many = At most 10 parameters
q-err-param-name = Parameter name: a Latin letter, then letters or digits, no repeats. Not pi, e, x.
q-err-param-range = Parameter "from" must not exceed "to", step above 0
q-err-var = The text uses a parameter that is not in the list
q-err-option-empty = Empty answer option
q-err-options-many = At most 20 options
q-err-options-few = At least two options are needed
q-err-shape = The fields do not fit the question type
q-err-correct = Mark the correct options
q-err-correct-one = Mark exactly one correct option
q-err-pairs = Fill both sides of each pair, at least two pairs
q-err-tolerance = Tolerance cannot be negative
q-err-answer-var = The answer has an unknown variable or parameter
q-err-answer-nan = The answer cannot be computed for some parameter values
q-err-formula-vars = Give the formula variables in Latin letters, e.g. x
q-err-accepted = Give at least one correct answer
q-err-tex-open = A formula is not closed with $
q-err-tex-empty = Empty formula $ $
q-err-img = Image not found. Upload it with "Add image".
q-err-img-type = A PNG, JPEG or WebP image is needed
q-err-img-big = The image is larger than 5 MB
q-err-graph = The graph is written incorrectly. Example: [graph: x^2 | x=-5..5]
q-err-graph-fn = The graph function cannot be read
q-err-graph-range = Graph range: smaller value first, e.g. x=-5..5
q-err-graph-point = A graph point is written as (1; 2)
expr-err-empty = Empty expression
expr-err-paren = A bracket is missing
expr-err-end = The expression is cut off
expr-err-char = Unknown sign in the expression
expr-err-deep = Too many nested brackets
expr-err-long = The expression is too long
expr-err-number = The number is written incorrectly

## Tests
tests-none = Nothing here yet
test-status-draft = Drafts
test-status-published = Published
test-badge-draft = Draft
test-badge-published = Published
test-badge-archived = Archived
test-status-archived = Archive
test-new = New test
test-title-placeholder = E.g. Quiz 1
test-create = Create
test-title = Title
test-max = Max points
test-assigned = Assigned to groups
test-settings = Test settings
test-limit = Time, min
test-limit-hint = Empty means no limit.
test-rule = Test result
test-rule-best = best attempt
test-rule-last = last attempt
test-flag-focus = Highlight after leaving the window
test-flag-away = …or seconds away
test-allow-mobile = Can be taken on a phone or tablet
test-items = Test questions
test-item = Question
test-items-empty = The test has no questions yet
test-items-empty-hint = Add questions from the bank or a section "N random from a topic".
test-pool-line = { $n } random from topic
test-add-question = Question from the bank
test-pick-question = Choose a question
test-add-pool = Random questions from a topic
test-pool-count = How many
test-pool-points = Points each
test-pool-hint = In brackets: how many questions the topic has now (yours and the department bank). Each student gets their own set.
test-publish = Publish
test-publish-hint = After publishing, questions do not change: make a copy to edit. Only a published test can be assigned.
test-frozen-hint = Questions of a published test do not change. Make a copy to edit.
test-copy = Make a copy
test-delete = Delete draft
test-assignments = Assignments
test-opens = Open from
test-closes = Open until
test-now = now
test-always = no deadline
test-done = Attempts submitted
test-closed = closed
test-close = Close
test-assign = Assign
test-assign-hint = Dates are optional: without them the test is open right away and always. You can close it any time.
test-no-groups = You have no groups in this department to assign to.
test-back = To the test
test-item-added = Question added
test-published = The test is published and can be assigned to groups
test-copied = Copy created as a draft
test-deleted = Draft deleted
test-archived = Test archived, assignments closed
test-assign-ok = Test assigned to the group
test-assignment-closed = Assignment closed, started attempts submitted
test-err-title = Title of 1 to 200 characters
test-err-limit = Check time and thresholds: whole numbers, time 1 to 1440 minutes
test-err-archived = The test is archived
test-err-published = The test is published, questions do not change. Make a copy.
test-err-question = Choose a question of this subject
test-err-dup = This question is already in the test
test-err-many = At most 200 rows in a test
test-err-pool-form = Choose a topic and 1 to 100 questions
test-err-empty = The test has no questions
test-err-pool = A topic does not have enough questions for that many random ones
test-err-not-published = Publish the test first
test-err-dates = Check the dates: "until" must be after "from"
test-err-assigned = The test is already assigned to this group

## Attempts (teacher)
att-none = No attempts yet
att-status = State
att-score = Points
att-device = Device
att-violations = Violations
att-started = Started
att-finished = Finished
att-viol-line = left the window { $f }, away { $s } s
att-viol-line2 = blocked actions { $b }, fullscreen exits { $x }
att-pending = { $n } to grade
att-st-in_progress = in progress
att-st-submitted = submitted
att-st-expired = time ran out
att-st-graded = graded
dev-desktop = computer
dev-phone = phone
dev-tablet = tablet
att-back = Back to attempts
att-answers = Answers
att-given = Answer
att-key = Correct
att-log = Attempt log
att-at = From start
att-event = Event
att-q = Question
att-duration = Duration
att-detail = Details
ev-start = attempt started
ev-submit = submitted
ev-time_expired = time ran out
ev-reload = page opened again
ev-blur = left the window
ev-tab_hidden = tab hidden
ev-fullscreen_exit = left fullscreen
ev-copy = copy
ev-paste = paste
ev-cut = cut
ev-select = text selection
ev-contextmenu = right click
ev-print = print
ev-hotkey = blocked key
ev-printscreen = screenshot (PrintScreen)
ev-mouse_leave = cursor outside the window
ev-devtools = developer tools seem open
ev-watermark_tamper = watermark changed or removed
ev-resize = window resized
ev-connection_lost = connection lost
ev-second_session = signed in from another device or browser
ev-stale_answer = answer not for the current question
ev-drag = drag and drop

## Student
my-open = Open now
my-upcoming = Opening soon
my-past = Closed
my-limit = { $m } min
my-until = until
my-from = from
my-start = Start
my-continue = Continue
my-again = Try again
my-pending = to be graded
my-attempts = { $n ->
    [one] { $n } attempt
   *[other] { $n } attempts
}
take-time = Time
take-no-limit = no limit
take-until = Submit by
take-counted = Counts
take-rules = Before you start
take-rule-1 = The test opens in fullscreen. Questions come one at a time, you cannot go back.
take-rule-2 = Each answer is saved on the server at once. If the network drops or you reload the page, answers and the timer are kept.
take-rule-3 = Leaving the window, copying, screenshots and leaving fullscreen are logged. The test is not stopped; the teacher decides.
take-rule-4 = Everyone gets their own numbers and order of options.
take-rule-honest = Nothing stops a phone photo of the screen, but every image carries your name.
take-closed = The test is closed now.
take-history = My attempts
take-err-closed = The test is closed now
take-err-mobile = This test can only be taken on a computer
take-err-answer = The answer does not fit the question
take-err-long = The answer is too long
take-err-stale = This question is already done. Showing the current one.
take-time-left = Time left
take-img-alt = Test question
take-answer = Answer
take-submit = Submit
take-done = All answers are saved. Press "Submit".
take-skip = The answer is empty. Press again to skip the question.
take-nan = This is not a number
take-offline = No connection
take-online = Connected
take-retry = No connection. The answer is kept here and will be sent when the connection is back.
take-fs-start = The test opens in fullscreen. The time is already running.
take-fs-button = Open the test
take-fs-back = You left fullscreen. This is logged.
take-dim = Return to the test window
take-q = Question {"{"}n{"}"} of {"{"}total{"}"}
take-points = points: {"{"}p{"}"}
take-h-single = Choose one option.
take-h-multiple = Choose all correct options.
take-h-ordering = Tap the letters in the correct order.
take-h-matching = Choose a letter for each number.
take-h-number = Enter a number.
take-h-formula = Enter a formula, e.g. 2*x + sin(x)^2. Below is how the server reads it.
take-h-short = Enter a short answer.
take-h-open = Write your answer. The teacher will grade it.
take-reset = Start over
take-photo = Attach a photo of the solution
take-photo-ok = Photo attached
take-none = —
take-left = Match:
take-right = Options:
res-attempt = attempt { $n }
res-submitted = Submitted.
res-expired = Time ran out, the work was submitted automatically.
res-answered = Answers: { $a } of { $n }.
res-pending = { $n ->
    [one] { $n } answer is waiting for the teacher, the score may rise.
   *[other] { $n } answers are waiting for the teacher, the score may rise.
}
res-review-later = The review with correct answers opens after grading.
res-to-test = To the test

## Guest mode
guest-enter = Enter as a guest
guest-enter-hint = No password. See every role and take a test on made-up data.
guest-title = Guest mode
guest-lead = All people, groups and results here are made up. You can take the tests as many times as you like. Other changes are not saved, and your attempts are deleted after you log out.
guest-bar = Guest mode. View as:
guest-as-admin = Administrator
guest-as-head = Head
guest-as-teacher = Teacher
guest-as-student = Student
guest-all = All tests and people
guest-tests = All tests
guest-test = Test
guest-questions = Questions
guest-actions = Actions
guest-see-questions = Questions
guest-take = Take
guest-people = Departments and teachers
guest-people-hint = Click a name to see the system as that person.
guest-readonly = Changes are turned off in guest mode. You can look at everything and take tests.
guest-err-attempts = A guest can start up to 50 attempts. Log out and enter as a guest again.
