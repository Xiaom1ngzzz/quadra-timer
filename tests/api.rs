use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use quadrant_focus::{app, open, AppState};
use serde_json::{json, Value};
use tower::ServiceExt;

fn test_app() -> axum::Router {
    app(AppState::new(open(":memory:").unwrap()))
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn create_start_stop_and_stats() {
    let app = test_app();

    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tasks?tz_offset=480")
                .header("content-type", "application/json")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(
                    json!({ "title": "写周报", "quadrant": 2 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let board = json_body(created).await;
    let id = board["tasks"][0]["id"].as_i64().unwrap();
    assert!(board["tasks"][0]["scheduled_on"].as_str().unwrap().len() == 10);

    let started = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/tasks/{id}/timer/start?tz_offset=480"))
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(started.status(), StatusCode::OK);
    let board = json_body(started).await;
    assert_eq!(board["active_task_id"], id);

    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;

    let stopped = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/tasks/{id}/timer/stop?tz_offset=480"))
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let board = json_body(stopped).await;
    assert!(board["tasks"][0]["total_seconds"].as_i64().unwrap() >= 1);
    assert_eq!(board["tasks"][0]["session_count"], 1);

    let stats = app
        .oneshot(
            Request::builder()
                .uri("/api/stats?range=all&tz_offset=480")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stats.status(), StatusCode::OK);
    let stats = json_body(stats).await;
    assert!(stats["total_seconds"].as_i64().unwrap() >= 1);
    assert_eq!(stats["by_quadrant"][1]["quadrant"], 2);
}

#[tokio::test]
async fn homepage_embeds_board_without_waiting_on_extra_requests() {
    let app = test_app();
    let response = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(html.contains("id=\"bootstrap-board\""));
    assert!(html.contains("\"tasks\":"));
    assert!(!html.contains("src=\"/app.js\""));
    assert!(html.contains("id=\"bootstrap-board\" type=\"application/json\">{"));
}

#[tokio::test]
async fn homepage_embeds_only_the_selected_stylesheet() {
    let response = test_app()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(bytes.to_vec()).unwrap();
    let mobile = cfg!(any(
        feature = "mobile",
        all(
            not(feature = "desktop"),
            any(target_os = "android", target_os = "ios")
        )
    ));
    assert_eq!(html.contains("--ui-platform: mobile;"), mobile);
    assert_eq!(html.contains("--ui-platform: desktop;"), !mobile);
}

#[tokio::test]
async fn parent_cannot_finish_until_subtasks_are_done() {
    let app = test_app();
    let created = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tasks?tz_offset=480")
                .header("content-type", "application/json")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(
                    json!({ "title": "准备出差", "quadrant": 2 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let parent_id = json_body(created).await["tasks"][0]["id"].as_i64().unwrap();
    let child = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tasks?tz_offset=480")
                .header("content-type", "application/json")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(
                    json!({ "title": "订车票", "quadrant": 1, "parent_id": parent_id }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let board = json_body(child).await;
    let child_id = board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["parent_id"] == parent_id)
        .unwrap()["id"]
        .as_i64()
        .unwrap();

    let nested = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tasks?tz_offset=480")
                .header("content-type", "application/json")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(
                    json!({ "title": "核对护照", "quadrant": 1, "parent_id": child_id }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(nested.status(), StatusCode::BAD_REQUEST);

    let blocked = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/tasks/{parent_id}?tz_offset=480"))
                .header("content-type", "application/json")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(json!({ "done": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::BAD_REQUEST);

    let finished_child = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/tasks/{child_id}?tz_offset=480"))
                .header("content-type", "application/json")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(json!({ "done": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(finished_child.status(), StatusCode::OK);

    let finished_parent = app
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/tasks/{parent_id}?tz_offset=480"))
                .header("content-type", "application/json")
                .header("sec-fetch-site", "same-origin")
                .body(Body::from(json!({ "done": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(finished_parent.status(), StatusCode::OK);
    let board = json_body(finished_parent).await;
    let parent = board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["id"] == parent_id)
        .unwrap();
    assert_eq!(parent["done"], true);
}

#[tokio::test]
async fn rejects_cross_site_writes() {
    let app = test_app();
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/tasks")
                .header("content-type", "application/json")
                .header("sec-fetch-site", "cross-site")
                .body(Body::from(
                    json!({ "title": "不该写入", "quadrant": 1 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}
