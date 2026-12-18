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
