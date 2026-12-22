// Страница теста. Вопрос приходит картинкой с сервера; здесь только поле
// ответа, таймер, пульс и защита из демо (01-tz.md, 5.5). Ключей и чисел
// в странице нет. Все нарушения пишутся в журнал, тест не прерывается.
(function () {
  'use strict';
  var body = document.body;
  var ID = body.getAttribute('data-attempt');
  var CSRF = body.getAttribute('data-csrf');
  var MARK = body.getAttribute('data-mark');
  var T = document.getElementById('i18n').dataset;
  var $ = function (id) { return document.getElementById(id); };
  var LETTERS = 'ABCDEFGHIJKLMNOPQRST';

  var S = { q: null, sel: [], order: [], pairs: [], photo: null, deadline: null, queue: [], finished: false,
            armed: false, blurAt: 0, hiddenAt: 0, devtools: false, sending: false, skipArmed: false, online: true };

  function api(method, path, data) {
    return fetch('/attempt/' + ID + path, {
      method: method, credentials: 'same-origin', cache: 'no-store',
      headers: data !== undefined ? { 'Content-Type': 'application/json', 'X-CSRF': CSRF } : { 'X-CSRF': CSRF },
      body: data !== undefined ? JSON.stringify(data) : undefined
    }).then(function (r) {
      setOnline(true);
      return r.json().catch(function () { return {}; }).then(function (j) { j._status = r.status; return j; });
    }, function (e) { setOnline(false); throw e; });
  }

  function setOnline(on) {
    if (S.online === on) return;
    S.online = on;
    $('net').textContent = on ? '' : T.offline;
    $('net').classList.toggle('off', !on);
  }

  // ---------- журнал ----------
  var last = {};
  function ev(kind, detail, ms, throttle) {
    if (!S.armed || S.finished) return;
    var now = Date.now();
    if (throttle && last[kind] && now - last[kind] < throttle) return;
    last[kind] = now;
    var e = { kind: kind, t: now };
    if (detail) e.detail = String(detail).slice(0, 200);
    if (typeof ms === 'number') e.ms = Math.max(0, Math.round(ms));
    S.queue.push(e);
    if (S.queue.length > 400) S.queue.splice(0, S.queue.length - 400);
  }

  function beat() {
    if (S.finished || S.sending) return;
    var batch = S.queue.splice(0, 200);
    S.sending = true;
    api('POST', '/heartbeat', { events: batch }).then(function (r) {
      S.sending = false;
      if (r._status !== 200) { S.queue = batch.concat(S.queue); return; }
      syncTimer(r.remaining_ms);
      if (r.status && r.status !== 'in_progress') toResult(r.result);
    }, function () { S.sending = false; S.queue = batch.concat(S.queue); });
  }

  // ---------- таймер: источник истины на сервере ----------
  function syncTimer(ms) {
    S.deadline = typeof ms === 'number' ? performance.now() + ms : null;
  }
  function tick() {
    var el = $('timer');
    if (S.deadline === null) { el.textContent = ''; return; }
    var left = Math.max(0, S.deadline - performance.now());
    var s = Math.ceil(left / 1000), h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60);
    el.textContent = (h ? h + ':' + String(m).padStart(2, '0') : String(m).padStart(2, '0')) + ':' + String(s % 60).padStart(2, '0');
    el.classList.toggle('low', s <= 60);
    if (left <= 0 && !S.finished) { S.deadline = null; load(); }
  }

  // ---------- вопрос ----------
  function toResult(url) {
    if (S.finished) return;
    S.finished = true;
    try { sessionStorage.removeItem('draft-' + ID); } catch (e) { /* нет хранилища */ }
    if (document.fullscreenElement) document.exitFullscreen().catch(function () {});
    location.replace(url || '/attempt/' + ID + '/result');
  }

  function load() {
    return api('GET', '/state').then(show, function () { setTimeout(load, 3000); });
  }

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }

  function show(v) {
    S.skipArmed = false;
    $('msg').textContent = '';
    if (v.status && v.status !== 'in_progress') return toResult(v.result);
    syncTimer(v.remaining_ms);
    var box = $('inputs');
    box.textContent = '';
    if (v.done) {
      S.q = null;
      $('qnum').textContent = '';
      $('qimg').removeAttribute('src');
      $('stage').classList.add('empty-stage');
      $('hint').textContent = T.done;
      $('btnNext').textContent = T.submit;
      $('btnNext').disabled = false;
      return;
    }
    $('stage').classList.remove('empty-stage');
    S.q = v; S.sel = []; S.order = []; S.pairs = []; S.photo = null;
    $('qnum').textContent = T.q.replace('{n}', v.pos + 1).replace('{total}', v.total) + ' · ' + T.points.replace('{p}', v.points);
    var w = Math.min(window.innerWidth, screen.width || window.innerWidth) < 700 ? 'n' : 'w';
    $('qimg').src = v.img + '?w=' + w;
    $('hint').textContent = body.querySelector('#i18n').getAttribute('data-h-' + v.kind) || '';
    buildInputs(v, box);
    restoreDraft();
    $('btnNext').textContent = T.answer;
    $('btnNext').disabled = false;
    buildWatermark();
  }

  function letterButtons(n, multi, box) {
    var wrap = el('div', 'ex-opts');
    for (var i = 0; i < n; i++) (function (i) {
      var b = el('button', 'ex-opt', LETTERS[i]);
      b.type = 'button';
      b.setAttribute('aria-pressed', 'false');
      b.addEventListener('click', function () {
        var k = S.sel.indexOf(i);
        if (!multi) S.sel = [];
        if (k >= 0 && multi) S.sel.splice(k, 1); else if (k < 0) S.sel.push(i);
        wrap.querySelectorAll('.ex-opt').forEach(function (o, j) { o.setAttribute('aria-pressed', String(S.sel.indexOf(j) >= 0)); });
        saveDraft();
      });
      wrap.appendChild(b);
    })(i);
    box.appendChild(wrap);
  }

  function buildInputs(v, box) {
    if (v.kind === 'single' || v.kind === 'multiple') return letterButtons(v.n, v.kind === 'multiple', box);
    if (v.kind === 'ordering') {
      var seq = el('p', 'ex-seq');
      var wrap = el('div', 'ex-opts');
      var redraw = function () {
        seq.textContent = S.order.length ? S.order.map(function (i) { return LETTERS[i]; }).join(' → ') : '…';
        wrap.querySelectorAll('.ex-opt').forEach(function (o, j) { o.disabled = S.order.indexOf(j) >= 0; });
        saveDraft();
      };
      for (var i = 0; i < v.n; i++) (function (i) {
        var b = el('button', 'ex-opt', LETTERS[i]);
        b.type = 'button';
        b.addEventListener('click', function () { if (S.order.indexOf(i) < 0) S.order.push(i); redraw(); });
        wrap.appendChild(b);
      })(i);
      var reset = el('button', 'btn btn-q btn-sm', T.reset);
      reset.type = 'button';
      reset.addEventListener('click', function () { S.order = []; redraw(); });
      box.appendChild(wrap); box.appendChild(seq); box.appendChild(reset);
      S.redraw = redraw;
      redraw();
      return;
    }
    if (v.kind === 'matching') {
      var grid = el('div', 'ex-match');
      for (var l = 0; l < v.left; l++) (function (l) {
        var row = el('label', 'ex-match-row');
        row.appendChild(el('span', 'ex-match-n', String(l + 1)));
        var s = el('select');
        var o0 = el('option', '', T.none); o0.value = ''; s.appendChild(o0);
        for (var r = 0; r < v.n; r++) { var o = el('option', '', LETTERS[r]); o.value = String(r); s.appendChild(o); }
        s.addEventListener('change', function () { S.pairs[l] = s.value === '' ? null : Number(s.value); saveDraft(); });
        row.appendChild(s);
        grid.appendChild(row);
      })(l);
      box.appendChild(grid);
      return;
    }
    var input;
    if (v.kind === 'open') {
      input = el('textarea', 'ex-text');
      input.rows = 6;
      input.maxLength = 5000;
    } else {
      input = el('input', 'ex-field' + (v.kind === 'formula' ? ' code' : ''));
      input.type = 'text';
      input.maxLength = v.kind === 'short_text' ? 300 : 200;
      if (v.kind === 'number') input.inputMode = 'decimal';
    }
    input.id = 'ans';
    input.autocomplete = 'off';
    input.spellcheck = false;
    input.setAttribute('autocapitalize', 'off');
    input.setAttribute('aria-label', $('hint').textContent);
    input.addEventListener('input', saveDraft);
    box.appendChild(input);
    if (v.kind === 'formula') formulaTools(box, input, v.vars || []);
    if (v.kind === 'open' && v.photo) photoInput(box);
    setTimeout(function () { input.focus(); }, 50);
  }

  // Ввод формулы: кнопки для частых знаков и предпросмотр, нарисованный сервером.
  function formulaTools(box, input, vars) {
    var keys = vars.concat(['^', '√', '(', ')', '/', '*', 'π', 'sin', 'cos', 'tg', 'ln', 'e']);
    var bar = el('div', 'ex-keys');
    keys.forEach(function (k) {
      var b = el('button', 'btn btn-sm', k);
      b.type = 'button';
      b.addEventListener('click', function () {
        var ins = k === '√' ? 'sqrt(' : /^(sin|cos|tg|ln)$/.test(k) ? k + '(' : k === 'π' ? 'pi' : k;
        var p = input.selectionStart != null ? input.selectionStart : input.value.length;
        input.value = input.value.slice(0, p) + ins + input.value.slice(input.selectionEnd != null ? input.selectionEnd : p);
        input.focus();
        input.setSelectionRange(p + ins.length, p + ins.length);
        input.dispatchEvent(new Event('input'));
      });
      bar.appendChild(b);
    });
    var prev = el('div', 'ex-preview');
    prev.setAttribute('aria-live', 'polite');
    box.appendChild(bar);
    box.appendChild(prev);
    var timer = 0, seq = 0;
    input.addEventListener('input', function () {
      clearTimeout(timer);
      var my = ++seq;
      timer = setTimeout(function () {
        var x = input.value.trim();
        if (!x) { prev.textContent = ''; return; }
        api('POST', '/tex', { expr: x }).then(function (r) {
          if (my !== seq) return;
          prev.textContent = '';
          if (r.error) { prev.appendChild(el('span', 'err-text', r.error)); return; }
          if (r.svg) {
            // SVG от MathJax на нашем сервере: без скриптов и ссылок (tools/mathjax/render.js).
            var tpl = document.createElement('template');
            tpl.innerHTML = r.svg;
            prev.appendChild(tpl.content);
          } else prev.appendChild(el('code', '', x));
        }, function () {});
      }, 350);
    });
  }

  function photoInput(box) {
    var lab = el('label', 'btn btn-sm ex-photo', T.photo);
    var f = el('input', 'sr');
    f.type = 'file';
    f.accept = 'image/png,image/jpeg,image/webp';
    f.setAttribute('capture', 'environment');
    lab.appendChild(f);
    var note = el('span', 'hint');
    f.addEventListener('change', function () {
      var file = f.files && f.files[0];
      if (!file) return;
      var fd = new FormData();
      fd.append('_csrf', CSRF);
      fd.append('file', file);
      note.textContent = '…';
      fetch('/attempt/' + ID + '/photo', { method: 'POST', body: fd, credentials: 'same-origin' })
        .then(function (r) { return r.json(); })
        .then(function (j) {
          if (j.error) { note.textContent = j.error; return; }
          S.photo = j.id; note.textContent = T.photoOk;
        }, function () { note.textContent = T.offline; });
    });
    box.appendChild(lab);
    box.appendChild(note);
  }

  // Набранный, но не отправленный ответ переживает перезагрузку страницы.
  function saveDraft() {
    if (!S.q) return;
    try {
      var a = $('ans');
      sessionStorage.setItem('draft-' + ID, JSON.stringify({ pos: S.q.pos, sel: S.sel, order: S.order, pairs: S.pairs, value: a ? a.value : null }));
    } catch (e) { /* нет хранилища */ }
  }
  function restoreDraft() {
    var d;
    try { d = JSON.parse(sessionStorage.getItem('draft-' + ID) || 'null'); } catch (e) { d = null; }
    if (!d || d.pos !== S.q.pos) return;
    S.sel = d.sel || []; S.order = d.order || []; S.pairs = d.pairs || [];
    document.querySelectorAll('.ex-opts .ex-opt').forEach(function (o, j) { o.setAttribute('aria-pressed', String(S.sel.indexOf(j) >= 0)); });
    if (S.redraw && S.q.kind === 'ordering') S.redraw();
    document.querySelectorAll('.ex-match select').forEach(function (s, l) { if (S.pairs[l] != null) s.value = String(S.pairs[l]); });
    if ($('ans') && d.value != null) $('ans').value = d.value;
  }

  function collect() {
    var q = S.q, a = { pos: q.pos }, empty = false;
    if (q.kind === 'single') { if (S.sel.length) a.choice = S.sel[0]; else empty = true; }
    else if (q.kind === 'multiple') { a.choices = S.sel.slice(); empty = !S.sel.length; }
    else if (q.kind === 'ordering') { a.order = S.order.slice(); empty = S.order.length < q.n; }
    else if (q.kind === 'matching') {
      a.pairs = []; for (var l = 0; l < q.left; l++) a.pairs.push(S.pairs[l] == null ? null : S.pairs[l]);
      empty = a.pairs.every(function (x) { return x === null; });
    } else {
      a.value = ($('ans').value || '').trim();
      empty = !a.value && !S.photo;
      if (q.kind === 'number' && a.value && !/^[-−]?\s*[\d\s]*([.,]\d+)?([eE][-+]?\d+)?$/.test(a.value)) return { bad: true };
      if (S.photo) a.photo = S.photo;
    }
    return { a: a, empty: empty };
  }

  var pending = null;
  function send(a) {
    pending = a;
    $('btnNext').disabled = true;
    api('POST', '/answer', a).then(function (r) {
      pending = null;
      if (r._status === 200) {
        try { sessionStorage.removeItem('draft-' + ID); } catch (e) { /* нет хранилища */ }
        return show(r);
      }
      if (r._status === 410) return toResult(r.result);
      if (r._status === 409) return load();
      $('msg').textContent = r.error || '';
      $('btnNext').disabled = false;
    }, function () {
      // Нет сети: повторяем тот же ответ, сервер примет его один раз.
      $('msg').textContent = T.retry;
      setTimeout(function () { if (pending) send(pending); }, 3000);
    });
  }

  function onNext() {
    if (!S.q) {
      $('btnNext').disabled = true;
      return api('POST', '/submit', {}).then(function (r) { toResult(r.result); }, function () { $('btnNext').disabled = false; $('msg').textContent = T.offline; });
    }
    var c = collect();
    if (c.bad) { $('msg').textContent = T.nan; return; }
    if (c.empty && !S.skipArmed) { S.skipArmed = true; $('msg').textContent = T.skip; return; }
    send(c.a);
  }

  // ---------- водяной знак поверх картинки ----------
  function buildWatermark() {
    var c = document.createElement('canvas');
    // Имя и дата уже впечатаны в картинку сервером; здесь только время, чтобы на фото экрана был виден момент.
    c.width = 360; c.height = 220;
    var x = c.getContext('2d');
    x.font = '13px Nunito, sans-serif';
    x.fillStyle = 'rgba(43,42,51,.10)';
    x.translate(40, 150); x.rotate(-0.3);
    x.fillText(new Date().toLocaleTimeString(document.documentElement.lang || 'ru', { hour: '2-digit', minute: '2-digit', hour12: false }), 0, 0);
    $('wm').style.backgroundImage = 'url(' + c.toDataURL() + ')';
  }

  // ---------- защита ----------
  function fsAvailable() { return !!(document.fullscreenEnabled && document.documentElement.requestFullscreen); }
  function askFullscreen(text) {
    if (!fsAvailable()) return;
    $('ovFsText').textContent = text;
    $('ovFs').hidden = false;
  }
  $('btnFs').addEventListener('click', function () {
    document.documentElement.requestFullscreen({ navigationUI: 'hide' }).catch(function () {}).then(function () {
      $('ovFs').hidden = true;
      start();
    });
  });

  var dimTimer = 0;
  function dim(on) { body.classList.toggle('dim', on); $('ovDim').hidden = !on; }
  function flashDim() { dim(true); clearTimeout(dimTimer); dimTimer = setTimeout(function () { if (document.hasFocus()) dim(false); }, 1500); }

  function arm() {
    S.armed = true;
    document.addEventListener('visibilitychange', function () {
      if (document.hidden) { S.hiddenAt = Date.now(); ev('tab_hidden'); beat(); }
      else if (S.hiddenAt) { ev('tab_hidden', 'back', Date.now() - S.hiddenAt); S.hiddenAt = 0; }
    });
    window.addEventListener('blur', function () { S.blurAt = Date.now(); dim(true); });
    window.addEventListener('focus', function () {
      dim(false);
      if (S.blurAt) { ev('blur', null, Date.now() - S.blurAt); S.blurAt = 0; }
    });
    document.addEventListener('fullscreenchange', function () {
      if (!document.fullscreenElement && !S.finished) { ev('fullscreen_exit'); beat(); askFullscreen(T.fsBack); }
    });
    ['copy', 'cut', 'paste'].forEach(function (t) {
      document.addEventListener(t, function (e) {
        e.preventDefault();
        if (e.clipboardData && t !== 'paste') e.clipboardData.setData('text/plain', '');
        ev(t);
      }, true);
    });
    document.addEventListener('contextmenu', function (e) { e.preventDefault(); ev('contextmenu', null, null, 800); }, true);
    document.addEventListener('selectstart', function (e) {
      if (e.target.closest && e.target.closest('input,textarea')) return;
      e.preventDefault(); ev('select', null, null, 3000);
    }, true);
    document.addEventListener('dragstart', function (e) { e.preventDefault(); ev('drag'); }, true);
    document.addEventListener('drop', function (e) { e.preventDefault(); ev('drag', 'drop'); }, true);
    document.addEventListener('keydown', function (e) {
      var k = e.key, code = e.code, ctrl = e.ctrlKey || e.metaKey, inField = !!(e.target.closest && e.target.closest('input,textarea'));
      var what = null;
      if (k === 'F12') what = 'F12';
      else if (ctrl && e.shiftKey && ['KeyI', 'KeyJ', 'KeyC', 'KeyK'].indexOf(code) >= 0) what = 'Ctrl+Shift+' + code.slice(3);
      else if (ctrl && ['KeyC', 'KeyX', 'KeyV', 'KeyP', 'KeyS', 'KeyU', 'KeyF', 'KeyG', 'KeyR', 'KeyO', 'KeyH', 'KeyJ'].indexOf(code) >= 0) what = 'Ctrl+' + code.slice(3);
      else if (ctrl && code === 'KeyA' && !inField) what = 'Ctrl+A';
      else if (k === 'F3' || k === 'F5' || k === 'F7') what = k;
      else if (k === 'PrintScreen') what = 'PrintScreen';
      else if (k === 'Meta' || k === 'OS') what = 'Win';
      else if (k === 'ContextMenu') what = 'ContextMenu';
      if (!what) return;
      e.preventDefault(); e.stopPropagation();
      ev(what === 'PrintScreen' ? 'printscreen' : 'hotkey', what);
      if (what === 'Win' || what === 'PrintScreen') flashDim();
    }, true);
    document.addEventListener('keyup', function (e) {
      if (e.key !== 'PrintScreen') return;
      flashDim();
      if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText('').catch(function () {});
      ev('printscreen', 'keyup', null, 500);
    }, true);
    window.addEventListener('beforeprint', function () { ev('print'); });
    document.documentElement.addEventListener('mouseleave', function () { body.classList.add('soft'); ev('mouse_leave', null, null, 2000); });
    document.documentElement.addEventListener('mouseenter', function () { body.classList.remove('soft'); });
    var size = innerWidth + 'x' + innerHeight;
    window.addEventListener('resize', function () {
      var now = innerWidth + 'x' + innerHeight;
      if (now === size) return;
      size = now;
      ev('resize', now, null, 1500);
    });
    window.addEventListener('pagehide', function () {
      // Последняя пачка событий уходит даже при закрытии вкладки.
      if (!S.queue.length || S.finished) return;
      var batch = S.queue.splice(0, 200);
      fetch('/attempt/' + ID + '/heartbeat', { method: 'POST', keepalive: true, credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json', 'X-CSRF': CSRF }, body: JSON.stringify({ events: batch }) }).catch(function () {});
    });
    // На телефоне масштаб пальцами меняет innerWidth, поэтому проверка только с мышью.
    if (!matchMedia('(pointer: coarse)').matches) setInterval(function () {
      var open = outerWidth - innerWidth > 170 || outerHeight - innerHeight > 220;
      if (open !== S.devtools) { S.devtools = open; if (open) ev('devtools'); }
    }, 1000);
    // Водяной знак нельзя тихо убрать: удаление и правка стиля фиксируются.
    new MutationObserver(function () {
      var wm = $('wm');
      if (!wm || !$('stage').contains(wm) || getComputedStyle(wm).display === 'none' || wm.style.opacity !== '' || wm.hidden) {
        ev('watermark_tamper');
        if (!wm) { wm = el('div', 'wm'); wm.id = 'wm'; $('stage').appendChild(wm); }
        wm.removeAttribute('style'); wm.hidden = false;
        buildWatermark();
      }
    }).observe($('stage'), { childList: true, subtree: true, attributes: true, attributeFilter: ['style', 'class', 'hidden'] });
    setInterval(beat, 5000);
  }

  var started = false;
  function start() {
    if (started) return;
    started = true;
    arm();
    load();
    setInterval(tick, 250);
  }

  $('btnNext').addEventListener('click', onNext);
  $('qimg').addEventListener('contextmenu', function (e) { e.preventDefault(); });
  window.addEventListener('online', function () { setOnline(true); beat(); });
  window.addEventListener('offline', function () { setOnline(false); });

  // Полноэкранный режим включается только по нажатию: первый экран просит нажать.
  if (fsAvailable() && !document.fullscreenElement) askFullscreen($('ovFsText').textContent);
  else start();
})();
