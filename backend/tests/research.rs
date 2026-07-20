use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use serde_json::json;
use tower::ServiceExt;

#[tokio::test]
async fn research_endpoint_accepts_non_empty_question() {
    let response = cognis_backend::app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/research")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "question": "What is local-first AI?" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = to_bytes(response.into_body(), 2048).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(
        body,
        json!({
            "status": "accepted",
            "question": "What is local-first AI?",
            "message": "Research pipeline is not implemented yet."
        })
    );
}

#[tokio::test]
async fn research_endpoint_allows_local_frontend_json_post() {
    let response = cognis_backend::app()
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/research")
                .header(header::ORIGIN, "http://localhost:3000")
                .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN),
        Some(&"http://localhost:3000".parse().unwrap())
    );
    assert_eq!(
        response.headers().get(header::ACCESS_CONTROL_ALLOW_HEADERS),
        Some(&"content-type".parse().unwrap())
    );
}

#[tokio::test]
async fn research_endpoint_rejects_empty_question() {
    let response = cognis_backend::app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/research")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "question": "   " }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let body = to_bytes(response.into_body(), 2048).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(
        body,
        json!({
            "error": "question_required",
            "message": "Question must not be empty."
        })
    );
}
