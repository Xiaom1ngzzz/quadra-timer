use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::db::{self, AppState};
use crate::error::AppResult;
use crate::identity::owner_from_headers;
use crate::models::{CreateTask, StatsQuery, UpdateTask};

const INDEX_HTML: &str = include_str!("../static/index.html");

#[cfg(all(feature = "desktop", feature = "mobile"))]
compile_error!("features `desktop` and `mobile` cannot be enabled together");

// Only the selected stylesheet is compiled into the binary.
#[cfg(any(
    feature = "mobile",
    all(
        not(feature = "desktop"),
        any(target_os = "android", target_os = "ios")
    )
))]
const STYLES_CSS: &str = include_str!("../static/mobile.css");
#[cfg(not(any(
    feature = "mobile",
    all(
        not(feature = "desktop"),
        any(target_os = "android", target_os = "ios")
    )
)))]
const STYLES_CSS: &str = include_str!("../static/desktop.css");

const APP_JS: &str = include_str!("../static/app.js");

#[derive(Debug, Deserialize)]
struct TzQuery {
    tz_offset: Option<i32>,
}

fn tz(query: &TzQuery) -> i32 {
    query.tz_offset.unwrap_or(0)
}

pub fn app(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/favicon.ico", get(favicon))
        .route("/styles.css", get(styles))
        .route("/app.js", get(script))
        .route("/api/board", get(board))
        .route("/api/tasks", post(create_task))
        .route("/api/tasks/{id}", patch(update_task).delete(delete_task))
        .route("/api/tasks/{id}/sessions", get(list_sessions))
        .route("/api/tasks/{id}/timer/start", post(start_timer))
        .route("/api/tasks/{id}/timer/stop", post(stop_timer))
        .route("/api/stats", get(stats))
        .layer(axum::middleware::from_fn(reject_cross_site_writes))
        .with_state(state)
}

async fn reject_cross_site_writes(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let writes = matches!(
        method,
        Method::POST | Method::PATCH | Method::PUT | Method::DELETE
    );
    if writes {
        if let Some(site) = request
            .headers()
            .get("sec-fetch-site")
            .and_then(|value| value.to_str().ok())
        {
            if site != "same-origin" && site != "none" {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({ "error": "拒绝跨站写入" })),
                )
                    .into_response();
            }
        }
    }
    next.run(request).await
}

async fn run_db<T, F>(work: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> AppResult<T> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| crate::error::AppError::Lock)?
}

fn render_index(board: &crate::models::BoardView) -> AppResult<String> {
    let json = serde_json::to_string(board)
        .map_err(|_| crate::error::AppError::Lock)?
        .replace('<', "\\u003c");
    let script = APP_JS.replace("</script", "<\\/script");
    Ok(INDEX_HTML
        .replace("/*__STYLES__*/", STYLES_CSS)
        .replace("__BOOTSTRAP__", &json)
        .replace("/*__SCRIPT__*/", &script))
}

fn private_headers() -> [(header::HeaderName, HeaderValue); 1] {
    [(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    )]
}

async fn index(State(state): State<AppState>, headers: HeaderMap) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let board = run_db(move || db::board(&state, &owner, 0)).await?;
    Ok((private_headers(), Html(render_index(&board)?)))
}

async fn favicon() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("image/svg+xml"),
        )],
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#1d1914"/><rect x="6" y="6" width="9" height="9" rx="2" fill="#b23a2f"/><rect x="17" y="6" width="9" height="9" rx="2" fill="#1f6f62"/><rect x="6" y="17" width="9" height="9" rx="2" fill="#b07d2a"/><rect x="17" y="17" width="9" height="9" rx="2" fill="#8b939c"/></svg>"##,
    )
}

async fn styles() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/css; charset=utf-8"),
        )],
        STYLES_CSS,
    )
}

async fn script() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/javascript; charset=utf-8"),
        )],
        APP_JS,
    )
}

async fn board(
    State(state): State<AppState>,
    Query(query): Query<TzQuery>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let offset = tz(&query);
    Ok((
        private_headers(),
        Json(run_db(move || db::board(&state, &owner, offset)).await?),
    ))
}

async fn create_task(
    State(state): State<AppState>,
    Query(query): Query<TzQuery>,
    headers: HeaderMap,
    Json(input): Json<CreateTask>,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let offset = tz(&query);
    Ok((
        private_headers(),
        Json(run_db(move || db::create_task(&state, &owner, input, offset)).await?),
    ))
}

async fn update_task(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<TzQuery>,
    headers: HeaderMap,
    Json(input): Json<UpdateTask>,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let offset = tz(&query);
    Ok((
        private_headers(),
        Json(run_db(move || db::update_task(&state, &owner, id, input, offset)).await?),
    ))
}

async fn delete_task(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<TzQuery>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let offset = tz(&query);
    Ok((
        private_headers(),
        Json(run_db(move || db::delete_task(&state, &owner, id, offset)).await?),
    ))
}

async fn start_timer(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<TzQuery>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let offset = tz(&query);
    Ok((
        private_headers(),
        Json(run_db(move || db::start_timer(&state, &owner, id, offset)).await?),
    ))
}

async fn stop_timer(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<TzQuery>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let offset = tz(&query);
    Ok((
        private_headers(),
        Json(run_db(move || db::stop_timer(&state, &owner, id, offset)).await?),
    ))
}

async fn list_sessions(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    Ok((
        private_headers(),
        Json(run_db(move || db::list_sessions(&state, &owner, id)).await?),
    ))
}

async fn stats(
    State(state): State<AppState>,
    Query(query): Query<StatsQuery>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let owner = owner_from_headers(&headers).await?;
    let range = query.range.clone().unwrap_or_else(|| "today".into());
    let offset = query.tz_offset.unwrap_or(0);
    Ok((
        private_headers(),
        Json(run_db(move || db::stats(&state, &owner, &range, offset)).await?),
    ))
}
