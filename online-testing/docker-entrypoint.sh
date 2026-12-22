#!/bin/sh
# Подготовка контейнера: папка базы и адрес клиента за прокси хостинга.
set -eu

# Диск хостинга подключается с владельцем root, а сервер работает от node.
mkdir -p /data
chown -R node:node /data

# Каждый хостинг кладёт адрес клиента в свой заголовок.
if [ -z "${CLIENT_IP_HEADER:-}" ]; then
  if [ -n "${RAILWAY_ENVIRONMENT_NAME:-}" ]; then
    export CLIENT_IP_HEADER=x-real-ip
  elif [ -n "${RENDER:-}" ]; then
    export CLIENT_IP_HEADER=cf-connecting-ip
  fi
fi

exec setpriv --reuid=node --regid=node --init-groups /app/zaochka-test "$@"
