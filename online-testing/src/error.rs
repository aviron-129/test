//! Ошибки обработчиков и их ответы.
//!
//! Чужой объект и объект, которого нет, дают одинаковый 404: так нельзя
//! перебором id узнать, что объект существует (03-screens-api.md, «API»).

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};

#[derive(Debug)]
pub enum AppError {
    /// Нет сессии: на страницу входа.
    Unauthenticated,
    /// Вход по временному паролю: сначала смена пароля.
    MustChangePassword,
    /// Объекта нет или он вне области пользователя.
    NotFound,
    /// Нет или неверный CSRF-токен, запрос с чужого сайта.
    Forbidden,
    /// Запрос собран неправильно (не пользовательская ошибка ввода).
    BadRequest,
    /// Слишком много попыток.
    RateLimited,
    Internal(String),
}

impl AppError {
    pub fn internal(msg: impl Into<String>) -> Self {
        AppError::Internal(msg.into())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Internal(format!("sqlite: {e}"))
    }
}

/// Страница ошибки на трёх языках сразу: в этот момент язык пользователя
/// может быть неизвестен (нет сессии), а текст короткий.
fn page(status: StatusCode, ru: &str, uz: &str, en: &str) -> Response {
    let body = format!(
        "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{code}</title><link rel=\"stylesheet\" href=\"/static/app.css?v={v}\"></head>\
         <body class=\"grid-bg\"><main class=\"wrap narrow\"><h1>{ru}</h1>\
         <p class=\"muted\" lang=\"uz\">{uz}</p><p class=\"muted\" lang=\"en\">{en}</p>\
         <p><a href=\"/\">На главную · Bosh sahifa · Home</a></p></main></body></html>",
        code = status.as_u16(),
        v = crate::STATIC_VERSION,
    );
    (
        status,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        body,
    )
        .into_response()
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::Unauthenticated => Redirect::to("/login").into_response(),
            AppError::MustChangePassword => Redirect::to("/password").into_response(),
            AppError::NotFound => page(
                StatusCode::NOT_FOUND,
                "Страница не найдена",
                "Sahifa topilmadi",
                "Page not found",
            ),
            AppError::Forbidden => page(
                StatusCode::FORBIDDEN,
                "Форма устарела. Вернитесь назад, обновите страницу и отправьте её снова",
                "Shakl eskirgan. Orqaga qayting, sahifani yangilang va qayta yuboring",
                "The form has expired. Go back, reload the page and submit it again",
            ),
            AppError::BadRequest => page(
                StatusCode::BAD_REQUEST,
                "Запрос не разобран",
                "Soʻrov tushunilmadi",
                "Bad request",
            ),
            AppError::RateLimited => page(
                StatusCode::TOO_MANY_REQUESTS,
                "Слишком много попыток. Подождите 15 минут",
                "Urinishlar juda koʻp. 15 daqiqa kuting",
                "Too many attempts. Wait 15 minutes",
            ),
            AppError::Internal(msg) => {
                tracing::error!(error = %msg, "внутренняя ошибка");
                page(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Ошибка на сервере. Повторите через минуту",
                    "Serverda xatolik. Bir daqiqadan keyin qayta urinib koʻring",
                    "Server error. Try again in a minute",
                )
            }
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;
