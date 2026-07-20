use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use cognis_backend::{
    RepositoryError, ResearchRepository, SearchError, SearchProvider, SearchResult,
    SourceFetchOutcome, SourceFetcher, SourceStatus, StoredSearchResult, StoredSourceChunk,
    StoredSourceContent,
};
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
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
        FakeSourceFetcher::new(HashMap::from([
            (
                "https://example.com/local-first".to_owned(),
                SourceFetchOutcome::Fetched {
                    title: "Local-first software".to_owned(),
                    content: "Local-first apps keep useful data close to the user.".to_owned(),
                },
            ),
            (
                "https://example.com/ai-research".to_owned(),
                SourceFetchOutcome::Fetched {
                    title: "AI research systems".to_owned(),
                    content: "Research systems gather evidence before answering.".to_owned(),
                },
            ),
        ])),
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
            sources: vec![
                StoredSourceContent {
                    result_rank: 1,
                    url: "https://example.com/local-first".to_owned(),
                    title: "Local-first software".to_owned(),
                    content: "Local-first apps keep useful data close to the user.".to_owned(),
                    status: SourceStatus::Fetched,
                    error_message: None,
                },
                StoredSourceContent {
                    result_rank: 2,
                    url: "https://example.com/ai-research".to_owned(),
                    title: "AI research systems".to_owned(),
                    content: "Research systems gather evidence before answering.".to_owned(),
                    status: SourceStatus::Fetched,
                    error_message: None,
                },
            ],
            chunks: vec![
                StoredSourceChunk {
                    result_rank: 1,
                    chunk_index: 0,
                    content: "Local-first apps keep useful data close to the user.".to_owned(),
                    character_count: 52,
                },
                StoredSourceChunk {
                    result_rank: 2,
                    chunk_index: 0,
                    content: "Research systems gather evidence before answering.".to_owned(),
                    character_count: 50,
                },
            ],
        })
    );
}

#[tokio::test]
async fn research_endpoint_records_source_fetch_failures_without_failing_request() {
    let recorded = Arc::new(Mutex::new(None));

    let response = cognis_backend::app_with_dependencies(
        FakeSearchProvider {
            result: Ok(vec![SearchResult {
                title: "Unavailable source".to_owned(),
                url: "https://example.com/unavailable".to_owned(),
                snippet: "This source cannot be fetched.".to_owned(),
            }]),
        },
        FakeResearchRepository {
            recorded: Arc::clone(&recorded),
            result: Ok(()),
        },
        FakeSourceFetcher::new(HashMap::from([(
            "https://example.com/unavailable".to_owned(),
            SourceFetchOutcome::Failed {
                error_message: "HTTP 503".to_owned(),
            },
        )])),
    )
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/research")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "question": "What happens when a source fails?" }).to_string(),
            ))
            .unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        recorded
            .lock()
            .unwrap()
            .as_ref()
            .map(|recorded| &recorded.sources),
        Some(&vec![StoredSourceContent {
            result_rank: 1,
            url: "https://example.com/unavailable".to_owned(),
            title: "Unavailable source".to_owned(),
            content: String::new(),
            status: SourceStatus::Failed,
            error_message: Some("HTTP 503".to_owned()),
        }])
    );
    assert_eq!(
        recorded
            .lock()
            .unwrap()
            .as_ref()
            .map(|recorded| &recorded.chunks),
        Some(&Vec::new())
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
    sources: Vec<StoredSourceContent>,
    chunks: Vec<StoredSourceChunk>,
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
        sources: &[StoredSourceContent],
        chunks: &[StoredSourceChunk],
    ) -> Result<(), RepositoryError> {
        *self.recorded.lock().unwrap() = Some(RecordedResearch {
            question: question.to_owned(),
            results: results.to_vec(),
            sources: sources.to_vec(),
            chunks: chunks.to_vec(),
        });

        self.result.clone()
    }
}

struct FakeSourceFetcher {
    outcomes: HashMap<String, SourceFetchOutcome>,
}

impl FakeSourceFetcher {
    fn new(outcomes: HashMap<String, SourceFetchOutcome>) -> Self {
        Self { outcomes }
    }
}

#[async_trait::async_trait]
impl SourceFetcher for FakeSourceFetcher {
    async fn fetch(&self, result: &SearchResult) -> SourceFetchOutcome {
        self.outcomes
            .get(&result.url)
            .cloned()
            .unwrap_or_else(|| SourceFetchOutcome::Failed {
                error_message: "No fake source outcome configured.".to_owned(),
            })
    }
}
