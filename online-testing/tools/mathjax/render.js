// Отрисовка LaTeX в SVG для сервера. Читает из stdin строки JSON
// {"tex": "...", "display": false}, на каждую пишет строку {"svg": "..."}
// или {"error": "..."}. Сервер держит процесс запущенным (01-tz.md, 2).
'use strict';
const readline = require('readline');
const {mathjax} = require('mathjax-full/js/mathjax.js');
const {TeX} = require('mathjax-full/js/input/tex.js');
const {SVG} = require('mathjax-full/js/output/svg.js');
const {liteAdaptor} = require('mathjax-full/js/adaptors/liteAdaptor.js');
const {RegisterHTMLHandler} = require('mathjax-full/js/handlers/html.js');

const adaptor = liteAdaptor();
RegisterHTMLHandler(adaptor);
// Без пакетов html, href и подобных: формула не должна давать ссылки и атрибуты.
// Обозначения, принятые в русских и узбекских учебниках.
const ruMacros = Object.fromEntries(
  ['tg', 'ctg', 'arctg', 'arcctg', 'sh', 'ch', 'th', 'cth', 'cosec']
    .map((n) => [n, `\\operatorname{${n}}`])
);
const packages = ['base', 'configmacros', 'ams', 'newcommand', 'noundefined', 'boldsymbol', 'braket', 'cancel', 'color', 'mathtools', 'mhchem', 'physics', 'upgreek', 'gensymb', 'textmacros'];
require('mathjax-full/js/input/tex/AllPackages.js');
const doc = mathjax.document('', {
  InputJax: new TeX({packages, macros: ruMacros, formatError: (jax, err) => { throw err; }}),
  OutputJax: new SVG({fontCache: 'local'}),
});

const rl = readline.createInterface({input: process.stdin, terminal: false});
rl.on('line', (line) => {
  let out;
  try {
    const req = JSON.parse(line);
    if (typeof req.tex !== 'string' || req.tex.length > 4000) throw new Error('bad request');
    const node = doc.convert(req.tex, {display: !!req.display});
    let svg = adaptor.innerHTML(node);
    if (/<a[\s>]|href="(?!#)/i.test(svg)) throw new Error('link in formula');
    out = {svg};
  } catch (e) {
    out = {error: String(e && e.message || e).slice(0, 200)};
  }
  process.stdout.write(JSON.stringify(out) + '\n');
});
