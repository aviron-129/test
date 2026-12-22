// Немного поведения поверх обычных форм. Без этого файла всё работает,
// пропадают только кнопки «Показать пароль», «Скопировать» и местное время.
(function () {
  'use strict';

  // Время: сервер пишет UTC, здесь переводим в часовой пояс браузера.
  var fmt = new Intl.DateTimeFormat(document.documentElement.lang || 'ru', {
    day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit'
  });
  document.querySelectorAll('time[data-ts]').forEach(function (el) {
    var ms = Number(el.getAttribute('data-ts'));
    if (!ms) return;
    var d = new Date(ms);
    el.dateTime = d.toISOString();
    el.textContent = fmt.format(d).replace(',', '');
  });

  // Показать или скрыть пароль.
  document.querySelectorAll('[data-toggle-pw]').forEach(function (btn) {
    var input = document.getElementById(btn.getAttribute('data-toggle-pw'));
    if (!input) return;
    btn.hidden = false;
    btn.setAttribute('aria-controls', input.id);
    btn.setAttribute('aria-pressed', 'false');
    btn.addEventListener('click', function () {
      var show = input.type === 'password';
      input.type = show ? 'text' : 'password';
      btn.textContent = btn.getAttribute(show ? 'data-hide' : 'data-show');
      btn.setAttribute('aria-pressed', String(show));
    });
  });

  // Скопировать временный пароль.
  document.querySelectorAll('[data-copy]').forEach(function (btn) {
    var src = btn.parentElement.querySelector('[data-copy-src]');
    if (!src || !navigator.clipboard) return;
    btn.hidden = false;
    var label = btn.textContent;
    btn.addEventListener('click', function () {
      navigator.clipboard.writeText(src.textContent.trim()).then(function () {
        btn.textContent = btn.getAttribute('data-done');
        setTimeout(function () { btn.textContent = label; }, 2000);
      });
    });
  });

  // Повторная отправка формы двойным нажатием создала бы второго пользователя.
  document.querySelectorAll('form[method=post]').forEach(function (f) {
    f.addEventListener('submit', function () {
      var b = f.querySelector('button[type=submit]:not([name])');
      if (b) setTimeout(function () { b.disabled = true; }, 0);
    });
  });
})();

// Форма правки, открытая карандашом: курсор сразу в первом поле.
(function () {
  'use strict';
  function focusFirst() {
    if (location.hash !== '#edit') return;
    var i = document.querySelector('#edit input:not([type=hidden])');
    if (i) i.focus({ preventScroll: true });
  }
  window.addEventListener('hashchange', focusFirst);
  focusFirst();
})();

// Импорт: смена любого поля сопоставления сразу перестраивает предпросмотр,
// а последнее сопоставление для файла того же вида запоминается в браузере
// (01-tz.md, 5.8, п. 4).
(function () {
  'use strict';
  var form = document.getElementById('imp-map');
  if (!form) return;
  var btn = form.querySelector('[data-nojs]');
  if (btn) btn.hidden = true;
  var cols = Array.prototype.slice.call(form.querySelectorAll('select[name^=c]'));
  var head = Array.prototype.map.call(form.querySelectorAll('tbody tr:first-child td'), function (td) {
    return td.textContent.trim();
  }).slice(1).join('|');
  var key = 'imp-map:' + cols.length + ':' + head;
  function save() {
    try {
      localStorage.setItem(key, JSON.stringify({
        cols: cols.map(function (s) { return s.value; }),
        start: form.elements.start.value
      }));
    } catch (e) { /* хранилище недоступно: просто не запоминаем */ }
  }
  form.querySelectorAll('[data-autosubmit]').forEach(function (el) {
    el.addEventListener('change', function () { save(); form.submit(); });
  });
  if (form.getAttribute('data-guessed') === '1') {
    var saved = null;
    try { saved = JSON.parse(localStorage.getItem(key) || 'null'); } catch (e) { saved = null; }
    if (saved && saved.cols && saved.cols.length === cols.length) {
      var same = saved.cols.every(function (v, i) { return cols[i].value === v; }) && saved.start === form.elements.start.value;
      if (!same) {
        saved.cols.forEach(function (v, i) { cols[i].value = v; });
        form.elements.start.value = saved.start;
        form.submit();
      }
    }
  }
})();

// Банк вопросов: темы только выбранного предмета; в редакторе видны и
// отправляются только поля выбранного вида; загрузка картинки вставляет
// [img:N] в текст.
(function () {
  'use strict';
  document.querySelectorAll('select[data-topics]').forEach(function (subj) {
    var topics = document.getElementById(subj.getAttribute('data-topics'));
    if (!topics) return;
    function sync() {
      Array.prototype.forEach.call(topics.options, function (o) {
        var s = o.getAttribute('data-subject');
        var show = !s || !subj.value || s === subj.value;
        o.hidden = !show;
        o.disabled = !show;
        if (!show && o.selected) topics.value = '';
      });
    }
    subj.addEventListener('change', sync);
    sync();
  });

  var form = document.getElementById('q-form');
  if (!form) return;
  var kind = form.elements.kind;
  function apply() {
    form.querySelectorAll('[data-kinds]').forEach(function (el) {
      var on = el.getAttribute('data-kinds').split(' ').indexOf(kind.value) >= 0;
      el.hidden = !on;
      var inputs = el.matches('input,textarea,select') ? [el] : el.querySelectorAll('input,textarea,select');
      Array.prototype.forEach.call(inputs, function (i) {
        // Поле, скрытое родителем, тоже выключено.
        var off = false;
        for (var p = i; p && p !== form; p = p.parentElement) {
          if (p.hasAttribute('data-kinds') && p.getAttribute('data-kinds').split(' ').indexOf(kind.value) < 0) { off = true; break; }
        }
        i.disabled = off;
      });
    });
    // У одного верного варианта отметки ведут себя как переключатель.
    if (kind.value === 'single') {
      var boxes = form.querySelectorAll('input[name=correct]');
      var seen = false;
      boxes.forEach(function (b) { if (b.checked) { if (seen) b.checked = false; seen = true; } });
    }
  }
  kind.addEventListener('change', apply);
  form.addEventListener('change', function (e) {
    var t = e.target;
    if (t.name === 'correct' && t.checked && kind.value === 'single') {
      form.querySelectorAll('input[name=correct]').forEach(function (b) { if (b !== t) b.checked = false; });
    }
  });
  apply();

  var err = document.getElementById('upload-err');
  form.querySelectorAll('input[type=file][data-into]').forEach(function (inp) {
    inp.addEventListener('change', function () {
      var file = inp.files && inp.files[0];
      if (!file) return;
      var target = document.getElementById(inp.getAttribute('data-into'));
      var fd = new FormData();
      fd.append('_csrf', form.elements._csrf.value);
      fd.append('file', file);
      err.textContent = '';
      fetch('/bank/media', { method: 'POST', body: fd, credentials: 'same-origin' })
        .then(function (r) { return r.json(); })
        .then(function (j) {
          if (j.error) { err.textContent = j.error; return; }
          var pos = target.selectionStart != null ? target.selectionStart : target.value.length;
          var v = target.value;
          var ins = (pos > 0 && v[pos - 1] !== '\n' ? '\n' : '') + j.markup + '\n';
          target.value = v.slice(0, pos) + ins + v.slice(pos);
          target.focus();
        })
        .catch(function () { err.textContent = inp.getAttribute('data-fail') || 'Ошибка'; })
        .then(function () { inp.value = ''; });
    });
  });
})();

// Часовой пояс браузера для полей даты и времени (назначение теста).
(function () {
  var off = String(new Date().getTimezoneOffset());
  document.querySelectorAll('input[data-tz]').forEach(function (i) { i.value = off; });
})();
