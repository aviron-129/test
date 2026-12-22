# Образ системы онлайн-тестирования (online-testing/) для хостинга.
# Лежит в корне, чтобы Railway и Render находили его сами. См. online-testing/DEPLOY.md.

FROM rust:1.97-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends gcc libc6-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY online-testing/Cargo.toml online-testing/Cargo.lock ./
# Сначала зависимости с пустым кодом: этот слой не пересобирается при правках системы.
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked && rm -rf src
COPY online-testing/ ./
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

FROM node:22-bookworm-slim AS mathjax
WORKDIR /mj
COPY online-testing/tools/mathjax/package.json online-testing/tools/mathjax/package-lock.json ./
RUN npm ci --omit=dev --no-audit --no-fund
COPY online-testing/tools/mathjax/render.js ./

# Node нужен только для формул: без него сервер работает, но показывает их текстом.
FROM node:22-bookworm-slim
WORKDIR /app
COPY --from=build /src/target/release/zaochka-test ./
COPY --from=mathjax /mj ./tools/mathjax
COPY docs/design-mockups/notebook/project/assets/misis-emblem.svg ./emblem.svg
COPY online-testing/docker-entrypoint.sh ./
RUN chmod 755 docker-entrypoint.sh
# На бесплатных тарифах 512 МБ на всё: не даём Node разрастаться.
ENV PORT=8080 NODE_OPTIONS=--max-old-space-size=128
# Страница гостя: список кафедр и преподавателей без входа. Выключить: переменная GUEST_MODE=0 в настройках хостинга.
ENV GUEST_MODE=1
EXPOSE 8080
ENTRYPOINT ["/app/docker-entrypoint.sh"]
CMD ["serve", "--db", "/data/app.db", "--secure-cookies", "--emblem", "/app/emblem.svg"]
