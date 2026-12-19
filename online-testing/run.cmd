@echo off
rem Сборка и запуск сервера на Windows. Запускать из папки online-testing.
chcp 65001 >nul
cd /d "%~dp0"

cargo build --release || exit /b 1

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
