use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use cognis_backend::{
    EmbeddingGenerator, EmbeddingOutcome, EmbeddingStatus, RepositoryError, ResearchRepository,
    RetrievedChunk, SearchError, SearchProvider, SearchResult, SourceFetchOutcome, SourceFetcher,
    SourceStatus, StoredChunkEmbedding, StoredSearchResult, StoredSourceChunk, StoredSourceContent,
    StoredVectorRecord, VectorRetrievalOutcome, VectorSearchHit, VectorStore, VectorStoreOutcome,
    VectorStoreStatus,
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
            "retrieval_status": "retrieved",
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
            ],
            "retrieved_chunks": []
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
            retrieved_chunks: Ok(Vec::new()),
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
        FakeEmbeddingGenerator::new(HashMap::from([
            (
                "Local-first apps keep useful data close to the user.".to_owned(),
                EmbeddingOutcome::Generated {
                    model: "fake-embedding-model".to_owned(),
                    vector: vec![0.1, 0.2, 0.3],
                },
            ),
            (
                "Research systems gather evidence before answering.".to_owned(),
                EmbeddingOutcome::Generated {
                    model: "fake-embedding-model".to_owned(),
                    vector: vec![0.4, 0.5, 0.6],
                },
            ),
        ])),
        FakeVectorStore::new(
            HashMap::from([
                (
                    (1, 0),
                    VectorStoreOutcome::Stored {
                        collection_name: "cognis_chunks".to_owned(),
                        point_id: "1-0".to_owned(),
                    },
                ),
                (
                    (2, 0),
                    VectorStoreOutcome::Stored {
                        collection_name: "cognis_chunks".to_owned(),
                        point_id: "2-0".to_owned(),
                    },
                ),
            ]),
            VectorRetrievalOutcome::Retrieved { hits: Vec::new() },
        ),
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
            embeddings: vec![
                StoredChunkEmbedding {
                    result_rank: 1,
                    chunk_index: 0,
                    model: "fake-embedding-model".to_owned(),
                    dimensions: 3,
                    vector: vec![0.1, 0.2, 0.3],
                    status: EmbeddingStatus::Generated,
                    error_message: None,
                },
                StoredChunkEmbedding {
                    result_rank: 2,
                    chunk_index: 0,
                    model: "fake-embedding-model".to_owned(),
                    dimensions: 3,
                    vector: vec![0.4, 0.5, 0.6],
                    status: EmbeddingStatus::Generated,
                    error_message: None,
                },
            ],
            vectors: vec![
                StoredVectorRecord {
                    result_rank: 1,
                    chunk_index: 0,
                    collection_name: "cognis_chunks".to_owned(),
                    point_id: "1-0".to_owned(),
                    status: VectorStoreStatus::Stored,
                    error_message: None,
                },
                StoredVectorRecord {
                    result_rank: 2,
                    chunk_index: 0,
                    collection_name: "cognis_chunks".to_owned(),
                    point_id: "2-0".to_owned(),
                    status: VectorStoreStatus::Stored,
                    error_message: None,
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
            retrieved_chunks: Ok(Vec::new()),
        },
        FakeSourceFetcher::new(HashMap::from([(
            "https://example.com/unavailable".to_owned(),
            SourceFetchOutcome::Failed {
                error_message: "HTTP 503".to_owned(),
            },
        )])),
        FakeEmbeddingGenerator::new(HashMap::new()),
        FakeVectorStore::new(
            HashMap::new(),
            VectorRetrievalOutcome::Retrieved { hits: Vec::new() },
        ),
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
    assert_eq!(
        recorded
            .lock()
            .unwrap()
            .as_ref()
            .map(|recorded| &recorded.embeddings),
        Some(&Vec::new())
    );
    assert_eq!(
        recorded
            .lock()
            .unwrap()
            .as_ref()
            .map(|recorded| &recorded.vectors),
        Some(&Vec::new())
    );
}

#[tokio::test]
async fn research_endpoint_records_embedding_failures_without_failing_request() {
    let recorded = Arc::new(Mutex::new(None));

    let response = cognis_backend::app_with_dependencies(
        FakeSearchProvider {
            result: Ok(vec![SearchResult {
                title: "Chunked source".to_owned(),
                url: "https://example.com/chunked".to_owned(),
                snippet: "A source that can be chunked.".to_owned(),
            }]),
        },
        FakeResearchRepository {
            recorded: Arc::clone(&recorded),
            result: Ok(()),
            retrieved_chunks: Ok(Vec::new()),
        },
        FakeSourceFetcher::new(HashMap::from([(
            "https://example.com/chunked".to_owned(),
            SourceFetchOutcome::Fetched {
                title: "Chunked source".to_owned(),
                content: "This chunk cannot be embedded.".to_owned(),
            },
        )])),
        FakeEmbeddingGenerator::new(HashMap::from([(
            "This chunk cannot be embedded.".to_owned(),
            EmbeddingOutcome::Failed {
                model: "fake-embedding-model".to_owned(),
                error_message: "Embedding service unavailable.".to_owned(),
            },
        )])),
        FakeVectorStore::new(
            HashMap::new(),
            VectorRetrievalOutcome::Retrieved { hits: Vec::new() },
        ),
    )
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/research")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "question": "What happens when embeddings fail?" }).to_string(),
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
            .map(|recorded| &recorded.embeddings),
        Some(&vec![StoredChunkEmbedding {
            result_rank: 1,
            chunk_index: 0,
            model: "fake-embedding-model".to_owned(),
            dimensions: 0,
            vector: Vec::new(),
            status: EmbeddingStatus::Failed,
            error_message: Some("Embedding service unavailable.".to_owned()),
        }])
    );
    assert_eq!(
        recorded
            .lock()
            .unwrap()
            .as_ref()
            .map(|recorded| &recorded.vectors),
        Some(&Vec::new())
    );
}

#[tokio::test]
async fn research_endpoint_records_vector_storage_failures_without_failing_request() {
    let recorded = Arc::new(Mutex::new(None));

    let response = cognis_backend::app_with_dependencies(
        FakeSearchProvider {
            result: Ok(vec![SearchResult {
                title: "Vector source".to_owned(),
                url: "https://example.com/vector".to_owned(),
                snippet: "A source that can be vectorized.".to_owned(),
            }]),
        },
        FakeResearchRepository {
            recorded: Arc::clone(&recorded),
            result: Ok(()),
            retrieved_chunks: Ok(Vec::new()),
        },
        FakeSourceFetcher::new(HashMap::from([(
            "https://example.com/vector".to_owned(),
            SourceFetchOutcome::Fetched {
                title: "Vector source".to_owned(),
                content: "This chunk should reach Qdrant.".to_owned(),
            },
        )])),
        FakeEmbeddingGenerator::new(HashMap::from([(
            "This chunk should reach Qdrant.".to_owned(),
            EmbeddingOutcome::Generated {
                model: "fake-embedding-model".to_owned(),
                vector: vec![0.1, 0.2, 0.3],
            },
        )])),
        FakeVectorStore::new(
            HashMap::from([(
                (1, 0),
                VectorStoreOutcome::Failed {
                    collection_name: "cognis_chunks".to_owned(),
                    point_id: "1-0".to_owned(),
                    error_message: "Qdrant unavailable.".to_owned(),
                },
            )]),
            VectorRetrievalOutcome::Retrieved { hits: Vec::new() },
        ),
    )
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/research")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "question": "What happens when vector storage fails?" }).to_string(),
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
            .map(|recorded| &recorded.vectors),
        Some(&vec![StoredVectorRecord {
            result_rank: 1,
            chunk_index: 0,
            collection_name: "cognis_chunks".to_owned(),
            point_id: "1-0".to_owned(),
            status: VectorStoreStatus::Failed,
            error_message: Some("Qdrant unavailable.".to_owned()),
        }])
    );
}

#[tokio::test]
async fn research_endpoint_returns_retrieved_chunks_from_vector_search() {
    let recorded = Arc::new(Mutex::new(None));

    let response = cognis_backend::app_with_dependencies(
        FakeSearchProvider {
            result: Ok(vec![SearchResult {
                title: "Retrieval source".to_owned(),
                url: "https://example.com/retrieval".to_owned(),
                snippet: "A source that can be retrieved.".to_owned(),
            }]),
        },
        FakeResearchRepository {
            recorded: Arc::clone(&recorded),
            result: Ok(()),
            retrieved_chunks: Ok(vec![RetrievedChunk {
                title: "Retrieval source".to_owned(),
                url: "https://example.com/retrieval".to_owned(),
                chunk_index: 0,
                content: "Useful evidence for retrieval.".to_owned(),
                score: 0.91,
            }]),
        },
        FakeSourceFetcher::new(HashMap::from([(
            "https://example.com/retrieval".to_owned(),
            SourceFetchOutcome::Fetched {
                title: "Retrieval source".to_owned(),
                content: "Useful evidence for retrieval.".to_owned(),
            },
        )])),
        FakeEmbeddingGenerator::new(HashMap::from([
            (
                "Useful evidence for retrieval.".to_owned(),
                EmbeddingOutcome::Generated {
                    model: "fake-embedding-model".to_owned(),
                    vector: vec![0.1, 0.2, 0.3],
                },
            ),
            (
                "How does retrieval work?".to_owned(),
                EmbeddingOutcome::Generated {
                    model: "fake-embedding-model".to_owned(),
                    vector: vec![0.4, 0.5, 0.6],
                },
            ),
        ])),
        FakeVectorStore::new(
            HashMap::from([(
                (1, 0),
                VectorStoreOutcome::Stored {
                    collection_name: "cognis_chunks".to_owned(),
                    point_id: "1-0".to_owned(),
                },
            )]),
            VectorRetrievalOutcome::Retrieved {
                hits: vec![VectorSearchHit {
                    collection_name: "cognis_chunks".to_owned(),
                    point_id: "1-0".to_owned(),
                    score: 0.91,
                }],
            },
        ),
    )
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/research")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "question": "How does retrieval work?" }).to_string(),
            ))
            .unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(body["retrieval_status"], json!("retrieved"));
    assert_eq!(
        body["retrieved_chunks"],
        json!([
            {
                "title": "Retrieval source",
                "url": "https://example.com/retrieval",
                "chunk_index": 0,
                "content": "Useful evidence for retrieval.",
                "score": 0.91
            }
        ])
    );
}

#[tokio::test]
async fn research_endpoint_keeps_search_response_when_vector_retrieval_fails() {
    let recorded = Arc::new(Mutex::new(None));

    let response = cognis_backend::app_with_dependencies(
        FakeSearchProvider {
            result: Ok(vec![SearchResult {
                title: "Vector source".to_owned(),
                url: "https://example.com/vector".to_owned(),
                snippet: "A source that can be vectorized.".to_owned(),
            }]),
        },
        FakeResearchRepository {
            recorded: Arc::clone(&recorded),
            result: Ok(()),
            retrieved_chunks: Ok(Vec::new()),
        },
        FakeSourceFetcher::new(HashMap::from([(
            "https://example.com/vector".to_owned(),
            SourceFetchOutcome::Fetched {
                title: "Vector source".to_owned(),
                content: "This chunk should reach Qdrant.".to_owned(),
            },
        )])),
        FakeEmbeddingGenerator::new(HashMap::from([
            (
                "This chunk should reach Qdrant.".to_owned(),
                EmbeddingOutcome::Generated {
                    model: "fake-embedding-model".to_owned(),
                    vector: vec![0.1, 0.2, 0.3],
                },
            ),
            (
                "What happens when vector retrieval fails?".to_owned(),
                EmbeddingOutcome::Generated {
                    model: "fake-embedding-model".to_owned(),
                    vector: vec![0.4, 0.5, 0.6],
                },
            ),
        ])),
        FakeVectorStore::new(
            HashMap::from([(
                (1, 0),
                VectorStoreOutcome::Stored {
                    collection_name: "cognis_chunks".to_owned(),
                    point_id: "1-0".to_owned(),
                },
            )]),
            VectorRetrievalOutcome::Failed {
                error_message: "Qdrant search unavailable.".to_owned(),
            },
        ),
    )
    .oneshot(
        Request::builder()
            .method("POST")
            .uri("/research")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "question": "What happens when vector retrieval fails?" }).to_string(),
            ))
            .unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(body["retrieval_status"], json!("failed"));
    assert_eq!(body["retrieved_chunks"], json!([]));
    assert_eq!(body["results"][0]["title"], json!("Vector source"));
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
    embeddings: Vec<StoredChunkEmbedding>,
    vectors: Vec<StoredVectorRecord>,
}

struct FakeResearchRepository {
    recorded: Arc<Mutex<Option<RecordedResearch>>>,
    result: Result<(), RepositoryError>,
    retrieved_chunks: Result<Vec<RetrievedChunk>, RepositoryError>,
}

#[async_trait::async_trait]
impl ResearchRepository for FakeResearchRepository {
    async fn store_search_results(
        &self,
        question: &str,
        results: &[StoredSearchResult],
        sources: &[StoredSourceContent],
        chunks: &[StoredSourceChunk],
        embeddings: &[StoredChunkEmbedding],
        vectors: &[StoredVectorRecord],
    ) -> Result<(), RepositoryError> {
        *self.recorded.lock().unwrap() = Some(RecordedResearch {
            question: question.to_owned(),
            results: results.to_vec(),
            sources: sources.to_vec(),
            chunks: chunks.to_vec(),
            embeddings: embeddings.to_vec(),
            vectors: vectors.to_vec(),
        });

        self.result.clone()
    }

    async fn find_retrieved_chunks(
        &self,
        _hits: &[VectorSearchHit],
    ) -> Result<Vec<RetrievedChunk>, RepositoryError> {
        self.retrieved_chunks.clone()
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

struct FakeEmbeddingGenerator {
    outcomes: HashMap<String, EmbeddingOutcome>,
}

impl FakeEmbeddingGenerator {
    fn new(outcomes: HashMap<String, EmbeddingOutcome>) -> Self {
        Self { outcomes }
    }
}

#[async_trait::async_trait]
impl EmbeddingGenerator for FakeEmbeddingGenerator {
    async fn embed(&self, chunk: &StoredSourceChunk) -> EmbeddingOutcome {
        self.outcomes
            .get(&chunk.content)
            .cloned()
            .unwrap_or_else(|| EmbeddingOutcome::Failed {
                model: "fake-embedding-model".to_owned(),
                error_message: "No fake embedding outcome configured.".to_owned(),
            })
    }
}

struct FakeVectorStore {
    outcomes: HashMap<(i32, i32), VectorStoreOutcome>,
    retrieval_outcome: VectorRetrievalOutcome,
}

impl FakeVectorStore {
    fn new(
        outcomes: HashMap<(i32, i32), VectorStoreOutcome>,
        retrieval_outcome: VectorRetrievalOutcome,
    ) -> Self {
        Self {
            outcomes,
            retrieval_outcome,
        }
    }
}

#[async_trait::async_trait]
impl VectorStore for FakeVectorStore {
    async fn store(&self, embedding: &StoredChunkEmbedding) -> VectorStoreOutcome {
        self.outcomes
            .get(&(embedding.result_rank, embedding.chunk_index))
            .cloned()
            .unwrap_or_else(|| VectorStoreOutcome::Failed {
                collection_name: "cognis_chunks".to_owned(),
                point_id: format!("{}-{}", embedding.result_rank, embedding.chunk_index),
                error_message: "No fake vector store outcome configured.".to_owned(),
            })
    }

    async fn retrieve(
        &self,
        _query_embedding: &StoredChunkEmbedding,
        _limit: usize,
    ) -> VectorRetrievalOutcome {
        self.retrieval_outcome.clone()
    }
}
