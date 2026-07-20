use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use cognis_backend::{
    RepositoryError, ResearchRepository, SearchError, SearchProvider, SearchResult,
    StoredSearchResult,
};
use serde_json::json;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

#[tokio::test]
async fn research_endpoint_returns_search_results_for_non_empty_question() {
    let response = cognis_backend::app_with_search_provider(FakeSearchProvider {
        result: Ok(vec![
            SearchResult {
                title: "Local-first software".to_owned(),
                url: "https://example.com/local-first".to_owned(),
                snippet: "Local-first apps keep useful data close to the user.".to_owned(),
            },
            SearchResult {
                title: "AI research systems".to_owned(),
                url: "https://example.com/ai-research".to_owned(),
                snippet: "Research systems gather evidence before answering.".to_owned(),
            },
        ]),
    })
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
            "status": "searched",
            "question": "What is local-first AI?",
            "message": "Search completed.",
            "results": [
                {
                    "title": "Local-first software",
                    "url": "https://example.com/local-first",
                    "snippet": "Local-first apps keep useful data close to the user."
                },
                {
                    "title": "AI research systems",
                    "url": "https://example.com/ai-research",
                    "snippet": "Research systems gather evidence before answering."
                }
            ]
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
    let response =
        cognis_backend::app_with_search_provider(FakeSearchProvider { result: Ok(vec![]) })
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

#[tokio::test]
async fn research_endpoint_returns_bad_gateway_when_search_fails() {
    let response = cognis_backend::app_with_search_provider(FakeSearchProvider {
        result: Err(SearchError),
    })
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

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);

    let body = to_bytes(response.into_body(), 2048).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(
        body,
        json!({
            "error": "search_unavailable",
            "message": "Search service is unavailable. Start SearXNG and try again."
        })
    );
}

#[tokio::test]
async fn research_endpoint_stores_question_and_search_result_metadata() {
    let recorded = Arc::new(Mutex::new(None));

    let response = cognis_backend::app_with_dependencies(
        FakeSearchProvider {
            result: Ok(vec![
                SearchResult {
                    title: "Local-first software".to_owned(),
                    url: "https://example.com/local-first".to_owned(),
                    snippet: "Local-first apps keep useful data close to the user.".to_owned(),
                },
                SearchResult {
                    title: "AI research systems".to_owned(),
                    url: "https://example.com/ai-research".to_owned(),
                    snippet: "Research systems gather evidence before answering.".to_owned(),
                },
            ]),
        },
        FakeResearchRepository {
            recorded: Arc::clone(&recorded),
            result: Ok(()),
        },
    )
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/research")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "question": "  What is local-first AI?  " }).to_string(),
            ))
            .unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        *recorded.lock().unwrap(),
        Some(RecordedResearch {
            question: "What is local-first AI?".to_owned(),
            results: vec![
                StoredSearchResult {
                    rank: 1,
                    title: "Local-first software".to_owned(),
                    url: "https://example.com/local-first".to_owned(),
                    snippet: "Local-first apps keep useful data close to the user.".to_owned(),
                },
                StoredSearchResult {
                    rank: 2,
                    title: "AI research systems".to_owned(),
                    url: "https://example.com/ai-research".to_owned(),
                    snippet: "Research systems gather evidence before answering.".to_owned(),
                },
            ],
        })
    );
}

struct FakeSearchProvider {
    result: Result<Vec<SearchResult>, SearchError>,
}

#[async_trait::async_trait]
impl SearchProvider for FakeSearchProvider {
    async fn search(&self, _query: &str) -> Result<Vec<SearchResult>, SearchError> {
        self.result.clone()
    }
}

#[derive(Debug, PartialEq)]
struct RecordedResearch {
    question: String,
    results: Vec<StoredSearchResult>,
}

struct FakeResearchRepository {
    recorded: Arc<Mutex<Option<RecordedResearch>>>,
    result: Result<(), RepositoryError>,
}

#[async_trait::async_trait]
impl ResearchRepository for FakeResearchRepository {
    async fn store_search_results(
        &self,
        question: &str,
        results: &[StoredSearchResult],
    ) -> Result<(), RepositoryError> {
        *self.recorded.lock().unwrap() = Some(RecordedResearch {
            question: question.to_owned(),
            results: results.to_vec(),
        });

        self.result.clone()
    }
}
