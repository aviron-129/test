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
