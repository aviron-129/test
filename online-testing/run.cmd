@echo off
rem Сборка и запуск сервера на Windows. Запускать из папки online-testing.
chcp 65001 >nul
cd /d "%~dp0"

cargo build --release || exit /b 1

rem Формулы рисует MathJax через Node.js. Без Node сервер работает, формулы видны текстом.
if not exist tools\mathjax\node_modules (
  where node >nul 2>nul
  if errorlevel 1 (
    echo Node.js не найден: формулы будут видны исходным текстом. Поставьте Node.js 18+ с nodejs.org.
  ) else (
    echo Ставлю MathJax для формул...
    pushd tools\mathjax
    call npm ci --no-audit --no-fund
    popd
  )
)

set EXE=target\release\zaochka-test.exe
set EMBLEM=..\docs\design-mockups\notebook\project\assets\misis-emblem.svg

if not exist data\app.db (
  echo Первый запуск: создаю администратора admin
  %EXE% create-admin admin "Администратор Системы" || exit /b 1
  echo Запомните временный пароль выше, при первом входе его попросят сменить.
  pause
)

if exist "%EMBLEM%" (
  %EXE% serve --emblem "%EMBLEM%"
) else (
  %EXE% serve
)
