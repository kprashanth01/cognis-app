use std::{collections::HashMap, env, sync::Arc, time::Duration};

use async_trait::async_trait;
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderValue, Method, StatusCode, header},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower_http::cors::CorsLayer;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
}

#[derive(Deserialize)]
struct ResearchRequest {
    question: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredSearchResult {
    pub rank: i32,
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SourceStatus {
    Fetched,
    Failed,
}

impl SourceStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Fetched => "fetched",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredSourceContent {
    pub result_rank: i32,
    pub url: String,
    pub title: String,
    pub content: String,
    pub status: SourceStatus,
    pub error_message: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredSourceChunk {
    pub result_rank: i32,
    pub chunk_index: i32,
    pub content: String,
    pub character_count: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EmbeddingStatus {
    Generated,
    Failed,
}

impl EmbeddingStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Generated => "generated",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredChunkEmbedding {
    pub result_rank: i32,
    pub chunk_index: i32,
    pub model: String,
    pub dimensions: i32,
    pub vector: Vec<f32>,
    pub status: EmbeddingStatus,
    pub error_message: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VectorStoreStatus {
    Stored,
    Failed,
}

impl VectorStoreStatus {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Stored => "stored",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredVectorRecord {
    pub result_rank: i32,
    pub chunk_index: i32,
    pub collection_name: String,
    pub point_id: String,
    pub status: VectorStoreStatus,
    pub error_message: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VectorStoreOutcome {
    Stored {
        collection_name: String,
        point_id: String,
    },
    Failed {
        collection_name: String,
        point_id: String,
        error_message: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VectorSearchHit {
    pub collection_name: String,
    pub point_id: String,
    pub score: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VectorRetrievalOutcome {
    Retrieved { hits: Vec<VectorSearchHit> },
    Failed { error_message: String },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RetrievedChunk {
    pub title: String,
    pub url: String,
    pub chunk_index: i32,
    pub content: String,
    pub score: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EmbeddingOutcome {
    Generated {
        model: String,
        vector: Vec<f32>,
    },
    Failed {
        model: String,
        error_message: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SourceFetchOutcome {
    Fetched { title: String, content: String },
    Failed { error_message: String },
}

#[derive(Clone, Debug)]
pub struct SearchError;

#[derive(Clone, Debug)]
pub struct RepositoryError;

#[derive(Debug)]
pub enum StartupError {
    Database(sqlx::Error),
    Migration(sqlx::migrate::MigrateError),
}

impl std::fmt::Display for StartupError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(error) => write!(formatter, "database startup failed: {error}"),
            Self::Migration(error) => write!(formatter, "database migration failed: {error}"),
        }
    }
}

impl std::error::Error for StartupError {}

impl From<sqlx::Error> for StartupError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<sqlx::migrate::MigrateError> for StartupError {
    fn from(error: sqlx::migrate::MigrateError) -> Self {
        Self::Migration(error)
    }
}

#[async_trait]
pub trait SearchProvider: Send + Sync {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError>;
}

#[async_trait]
pub trait SourceFetcher: Send + Sync {
    async fn fetch(&self, result: &SearchResult) -> SourceFetchOutcome;
}

#[async_trait]
pub trait EmbeddingGenerator: Send + Sync {
    async fn embed(&self, chunk: &StoredSourceChunk) -> EmbeddingOutcome;
}

#[async_trait]
pub trait VectorStore: Send + Sync {
    async fn store(&self, embedding: &StoredChunkEmbedding) -> VectorStoreOutcome;

    async fn retrieve(
        &self,
        query_embedding: &StoredChunkEmbedding,
        limit: usize,
    ) -> VectorRetrievalOutcome;
}

#[async_trait]
pub trait ResearchRepository: Send + Sync {
    async fn store_search_results(
        &self,
        question: &str,
        results: &[StoredSearchResult],
        sources: &[StoredSourceContent],
        chunks: &[StoredSourceChunk],
        embeddings: &[StoredChunkEmbedding],
        vectors: &[StoredVectorRecord],
    ) -> Result<(), RepositoryError>;

    async fn find_retrieved_chunks(
        &self,
        hits: &[VectorSearchHit],
    ) -> Result<Vec<RetrievedChunk>, RepositoryError>;
}

#[derive(Clone)]
struct AppState {
    search_provider: Arc<dyn SearchProvider>,
    source_fetcher: Arc<dyn SourceFetcher>,
    embedding_generator: Arc<dyn EmbeddingGenerator>,
    vector_store: Arc<dyn VectorStore>,
    research_repository: Arc<dyn ResearchRepository>,
}

#[derive(Serialize)]
struct ResearchResponse {
    status: &'static str,
    question: String,
    message: &'static str,
    results: Vec<SearchResult>,
    retrieval_status: &'static str,
    retrieved_chunks: Vec<RetrievedChunk>,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: &'static str,
    message: &'static str,
}

pub fn app() -> Router {
    app_with_search_provider(SearxngSearchProvider::from_env())
}

pub async fn app_from_env() -> Result<Router, StartupError> {
    let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://cognis:cognis@127.0.0.1:5433/cognis?sslmode=disable".to_owned()
    });
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    Ok(app_with_dependencies(
        SearxngSearchProvider::from_env(),
        PostgresResearchRepository { pool },
        HtmlSourceFetcher::new(),
        DeterministicEmbeddingGenerator,
        QdrantVectorStore::from_env(),
    ))
}

pub fn app_with_search_provider(search_provider: impl SearchProvider + 'static) -> Router {
    app_with_dependencies(
        search_provider,
        NoopResearchRepository,
        NoopSourceFetcher,
        DeterministicEmbeddingGenerator,
        NoopVectorStore,
    )
}

pub fn app_with_dependencies(
    search_provider: impl SearchProvider + 'static,
    research_repository: impl ResearchRepository + 'static,
    source_fetcher: impl SourceFetcher + 'static,
    embedding_generator: impl EmbeddingGenerator + 'static,
    vector_store: impl VectorStore + 'static,
) -> Router {
    let state = AppState {
        search_provider: Arc::new(search_provider),
        source_fetcher: Arc::new(source_fetcher),
        embedding_generator: Arc::new(embedding_generator),
        vector_store: Arc::new(vector_store),
        research_repository: Arc::new(research_repository),
    };

    Router::new()
        .route("/health", get(health))
        .route("/research", post(research))
        .with_state(state)
        .layer(local_frontend_cors())
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

async fn research(
    State(state): State<AppState>,
    Json(payload): Json<ResearchRequest>,
) -> Result<Json<ResearchResponse>, (StatusCode, Json<ErrorResponse>)> {
    let question = payload.question.trim();

    if question.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "question_required",
                message: "Question must not be empty.",
            }),
        ));
    }

    let results = state.search_provider.search(question).await.map_err(|_| {
        (
            StatusCode::BAD_GATEWAY,
            Json(ErrorResponse {
                error: "search_unavailable",
                message: "Search service is unavailable. Start SearXNG and try again.",
            }),
        )
    })?;

    let stored_results = results
        .iter()
        .enumerate()
        .map(|(index, result)| StoredSearchResult {
            rank: (index + 1) as i32,
            title: result.title.clone(),
            url: result.url.clone(),
            snippet: result.snippet.clone(),
        })
        .collect::<Vec<_>>();

    let mut sources = Vec::with_capacity(results.len());
    for (result, stored_result) in results.iter().zip(stored_results.iter()) {
        let outcome = state.source_fetcher.fetch(result).await;
        sources.push(source_content_from_outcome(
            result,
            stored_result.rank,
            outcome,
        ));
    }

    let chunks = chunks_from_sources(&sources);
    let mut embeddings = Vec::with_capacity(chunks.len());
    for chunk in &chunks {
        let outcome = state.embedding_generator.embed(chunk).await;
        embeddings.push(embedding_from_outcome(chunk, outcome));
    }
    let mut vectors = Vec::with_capacity(embeddings.len());
    for embedding in embeddings
        .iter()
        .filter(|embedding| embedding.status == EmbeddingStatus::Generated)
    {
        let outcome = state.vector_store.store(embedding).await;
        vectors.push(vector_record_from_outcome(embedding, outcome));
    }

    state
        .research_repository
        .store_search_results(
            question,
            &stored_results,
            &sources,
            &chunks,
            &embeddings,
            &vectors,
        )
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: "persistence_failed",
                    message: "Research results could not be saved. Try again.",
                }),
            )
        })?;

    let (retrieval_status, retrieved_chunks) = retrieve_chunks_for_question(&state, question).await;

    Ok(Json(ResearchResponse {
        status: "searched",
        question: question.to_owned(),
        message: "Search completed.",
        results,
        retrieval_status,
        retrieved_chunks,
    }))
}

async fn retrieve_chunks_for_question(
    state: &AppState,
    question: &str,
) -> (&'static str, Vec<RetrievedChunk>) {
    let query_chunk = StoredSourceChunk {
        result_rank: 0,
        chunk_index: 0,
        content: question.to_owned(),
        character_count: question.chars().count() as i32,
    };

    let query_embedding = match state.embedding_generator.embed(&query_chunk).await {
        EmbeddingOutcome::Generated { model, vector } => StoredChunkEmbedding {
            result_rank: query_chunk.result_rank,
            chunk_index: query_chunk.chunk_index,
            model,
            dimensions: vector.len() as i32,
            vector,
            status: EmbeddingStatus::Generated,
            error_message: None,
        },
        EmbeddingOutcome::Failed { .. } => return ("failed", Vec::new()),
    };

    let hits = match state.vector_store.retrieve(&query_embedding, 5).await {
        VectorRetrievalOutcome::Retrieved { hits } => hits,
        VectorRetrievalOutcome::Failed { .. } => return ("failed", Vec::new()),
    };

    if hits.is_empty() {
        return ("retrieved", Vec::new());
    }

    match state.research_repository.find_retrieved_chunks(&hits).await {
        Ok(chunks) => ("retrieved", chunks),
        Err(_) => ("failed", Vec::new()),
    }
}

fn embedding_from_outcome(
    chunk: &StoredSourceChunk,
    outcome: EmbeddingOutcome,
) -> StoredChunkEmbedding {
    match outcome {
        EmbeddingOutcome::Generated { model, vector } => StoredChunkEmbedding {
            result_rank: chunk.result_rank,
            chunk_index: chunk.chunk_index,
            model,
            dimensions: vector.len() as i32,
            vector,
            status: EmbeddingStatus::Generated,
            error_message: None,
        },
        EmbeddingOutcome::Failed {
            model,
            error_message,
        } => StoredChunkEmbedding {
            result_rank: chunk.result_rank,
            chunk_index: chunk.chunk_index,
            model,
            dimensions: 0,
            vector: Vec::new(),
            status: EmbeddingStatus::Failed,
            error_message: Some(error_message),
        },
    }
}

fn vector_record_from_outcome(
    embedding: &StoredChunkEmbedding,
    outcome: VectorStoreOutcome,
) -> StoredVectorRecord {
    match outcome {
        VectorStoreOutcome::Stored {
            collection_name,
            point_id,
        } => StoredVectorRecord {
            result_rank: embedding.result_rank,
            chunk_index: embedding.chunk_index,
            collection_name,
            point_id,
            status: VectorStoreStatus::Stored,
            error_message: None,
        },
        VectorStoreOutcome::Failed {
            collection_name,
            point_id,
            error_message,
        } => StoredVectorRecord {
            result_rank: embedding.result_rank,
            chunk_index: embedding.chunk_index,
            collection_name,
            point_id,
            status: VectorStoreStatus::Failed,
            error_message: Some(error_message),
        },
    }
}

fn source_content_from_outcome(
    result: &SearchResult,
    result_rank: i32,
    outcome: SourceFetchOutcome,
) -> StoredSourceContent {
    match outcome {
        SourceFetchOutcome::Fetched { title, content } => StoredSourceContent {
            result_rank,
            url: result.url.clone(),
            title: fallback_to_result_title(title, result),
            content,
            status: SourceStatus::Fetched,
            error_message: None,
        },
        SourceFetchOutcome::Failed { error_message } => StoredSourceContent {
            result_rank,
            url: result.url.clone(),
            title: result.title.clone(),
            content: String::new(),
            status: SourceStatus::Failed,
            error_message: Some(error_message),
        },
    }
}

fn fallback_to_result_title(title: String, result: &SearchResult) -> String {
    let trimmed_title = title.trim();

    if trimmed_title.is_empty() {
        return result.title.clone();
    }

    trimmed_title.to_owned()
}

const SOURCE_CHUNK_TARGET_CHARS: usize = 1_200;

fn chunks_from_sources(sources: &[StoredSourceContent]) -> Vec<StoredSourceChunk> {
    sources
        .iter()
        .filter(|source| source.status == SourceStatus::Fetched)
        .flat_map(chunks_from_source)
        .collect()
}

fn chunks_from_source(source: &StoredSourceContent) -> Vec<StoredSourceChunk> {
    chunk_text(&source.content, SOURCE_CHUNK_TARGET_CHARS)
        .into_iter()
        .enumerate()
        .map(|(index, content)| StoredSourceChunk {
            result_rank: source.result_rank,
            chunk_index: index as i32,
            character_count: content.chars().count() as i32,
            content,
        })
        .collect()
}

fn chunk_text(content: &str, target_chars: usize) -> Vec<String> {
    let normalized_content = normalize_whitespace(content);

    if normalized_content.is_empty() {
        return Vec::new();
    }

    let mut chunks = Vec::new();
    let mut current_chunk = String::new();

    for word in normalized_content.split_whitespace() {
        let projected_len = current_chunk.chars().count()
            + word.chars().count()
            + usize::from(!current_chunk.is_empty());

        if projected_len > target_chars && !current_chunk.is_empty() {
            chunks.push(current_chunk);
            current_chunk = String::new();
        }

        if !current_chunk.is_empty() {
            current_chunk.push(' ');
        }
        current_chunk.push_str(word);
    }

    if !current_chunk.is_empty() {
        chunks.push(current_chunk);
    }

    chunks
}

#[derive(Clone)]
struct SearxngSearchProvider {
    base_url: String,
    client: reqwest::Client,
}

impl SearxngSearchProvider {
    fn from_env() -> Self {
        Self {
            base_url: env::var("SEARXNG_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8888".to_owned()),
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl SearchProvider for SearxngSearchProvider {
    async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError> {
        let url = reqwest::Url::parse(&self.base_url)
            .and_then(|base_url| base_url.join("/search"))
            .map_err(|_| SearchError)?;

        let response = self
            .client
            .get(url)
            .query(&[("q", query), ("format", "json")])
            .send()
            .await
            .map_err(|_| SearchError)?
            .error_for_status()
            .map_err(|_| SearchError)?
            .json::<SearxngResponse>()
            .await
            .map_err(|_| SearchError)?;

        Ok(response
            .results
            .into_iter()
            .take(5)
            .map(|result| SearchResult {
                title: result.title,
                url: result.url,
                snippet: result.content.unwrap_or_default(),
            })
            .collect())
    }
}

#[derive(Deserialize)]
struct SearxngResponse {
    results: Vec<SearxngResult>,
}

#[derive(Deserialize)]
struct SearxngResult {
    title: String,
    url: String,
    content: Option<String>,
}

#[derive(Clone)]
struct HtmlSourceFetcher {
    client: reqwest::Client,
}

impl HtmlSourceFetcher {
    fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .expect("HTTP client configuration should be valid"),
        }
    }
}

#[async_trait]
impl SourceFetcher for HtmlSourceFetcher {
    async fn fetch(&self, result: &SearchResult) -> SourceFetchOutcome {
        let response = match self.client.get(&result.url).send().await {
            Ok(response) => response,
            Err(error) => {
                return SourceFetchOutcome::Failed {
                    error_message: error.to_string(),
                };
            }
        };

        let response = match response.error_for_status() {
            Ok(response) => response,
            Err(error) => {
                return SourceFetchOutcome::Failed {
                    error_message: error.to_string(),
                };
            }
        };

        match response.text().await {
            Ok(html) => SourceFetchOutcome::Fetched {
                title: extract_title(&html).unwrap_or_else(|| result.title.clone()),
                content: extract_readable_text(&html),
            },
            Err(error) => SourceFetchOutcome::Failed {
                error_message: error.to_string(),
            },
        }
    }
}

fn extract_title(html: &str) -> Option<String> {
    let lower_html = html.to_ascii_lowercase();
    let start = lower_html.find("<title>")? + "<title>".len();
    let end = lower_html[start..].find("</title>")? + start;

    Some(decode_basic_html_entities(html[start..end].trim()).to_owned())
}

fn extract_readable_text(html: &str) -> String {
    let html = strip_html_blocks(html, &["script", "style"]);
    let mut text = String::new();
    let mut inside_tag = false;

    for character in html.chars() {
        match character {
            '<' => inside_tag = true,
            '>' => {
                inside_tag = false;
                text.push(' ');
            }
            _ if !inside_tag => text.push(character),
            _ => {}
        }
    }

    normalize_whitespace(&decode_basic_html_entities(&text))
}

fn strip_html_blocks(html: &str, tag_names: &[&str]) -> String {
    let mut cleaned = html.to_owned();

    for tag_name in tag_names {
        loop {
            let lower_cleaned = cleaned.to_ascii_lowercase();
            let Some(start) = lower_cleaned.find(&format!("<{tag_name}")) else {
                break;
            };
            let Some(relative_end) = lower_cleaned[start..].find(&format!("</{tag_name}>")) else {
                break;
            };
            let end = start + relative_end + tag_name.len() + "</>".len();

            cleaned.replace_range(start..end, " ");
        }
    }

    cleaned
}

fn decode_basic_html_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct NoopResearchRepository;

#[async_trait]
impl ResearchRepository for NoopResearchRepository {
    async fn store_search_results(
        &self,
        _question: &str,
        _results: &[StoredSearchResult],
        _sources: &[StoredSourceContent],
        _chunks: &[StoredSourceChunk],
        _embeddings: &[StoredChunkEmbedding],
        _vectors: &[StoredVectorRecord],
    ) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn find_retrieved_chunks(
        &self,
        _hits: &[VectorSearchHit],
    ) -> Result<Vec<RetrievedChunk>, RepositoryError> {
        Ok(Vec::new())
    }
}

struct NoopSourceFetcher;

#[async_trait]
impl SourceFetcher for NoopSourceFetcher {
    async fn fetch(&self, result: &SearchResult) -> SourceFetchOutcome {
        SourceFetchOutcome::Fetched {
            title: result.title.clone(),
            content: result.snippet.clone(),
        }
    }
}

struct DeterministicEmbeddingGenerator;

#[async_trait]
impl EmbeddingGenerator for DeterministicEmbeddingGenerator {
    async fn embed(&self, chunk: &StoredSourceChunk) -> EmbeddingOutcome {
        EmbeddingOutcome::Generated {
            model: "cognis-dev-hash-embedding-v1".to_owned(),
            vector: deterministic_embedding(&chunk.content),
        }
    }
}

fn deterministic_embedding(content: &str) -> Vec<f32> {
    const DIMENSIONS: usize = 8;
    let mut vector = vec![0.0; DIMENSIONS];

    for (index, byte) in content.bytes().enumerate() {
        let slot = index % DIMENSIONS;
        vector[slot] += f32::from(byte) / 255.0;
    }

    let magnitude = vector.iter().map(|value| value * value).sum::<f32>().sqrt();

    if magnitude > 0.0 {
        for value in &mut vector {
            *value /= magnitude;
        }
    }

    vector
}

struct NoopVectorStore;

#[async_trait]
impl VectorStore for NoopVectorStore {
    async fn store(&self, embedding: &StoredChunkEmbedding) -> VectorStoreOutcome {
        VectorStoreOutcome::Stored {
            collection_name: "cognis_chunks".to_owned(),
            point_id: vector_point_id(embedding),
        }
    }

    async fn retrieve(
        &self,
        _query_embedding: &StoredChunkEmbedding,
        _limit: usize,
    ) -> VectorRetrievalOutcome {
        VectorRetrievalOutcome::Retrieved { hits: Vec::new() }
    }
}

fn vector_point_id(embedding: &StoredChunkEmbedding) -> String {
    format!("{}-{}", embedding.result_rank, embedding.chunk_index)
}

#[derive(Clone)]
struct QdrantVectorStore {
    base_url: String,
    collection_name: String,
    client: reqwest::Client,
}

impl QdrantVectorStore {
    fn from_env() -> Self {
        Self {
            base_url: env::var("QDRANT_URL").unwrap_or_else(|_| "http://127.0.0.1:6333".to_owned()),
            collection_name: env::var("QDRANT_COLLECTION")
                .unwrap_or_else(|_| "cognis_chunks".to_owned()),
            client: reqwest::Client::new(),
        }
    }

    async fn ensure_collection(&self, vector_size: usize) -> Result<(), String> {
        let url = reqwest::Url::parse(&self.base_url)
            .and_then(|base_url| base_url.join(&format!("/collections/{}", self.collection_name)))
            .map_err(|error| error.to_string())?;

        let response = self
            .client
            .put(url)
            .json(&QdrantCreateCollectionRequest {
                vectors: QdrantVectorConfig {
                    size: vector_size,
                    distance: "Cosine",
                },
            })
            .send()
            .await
            .map_err(|error| error.to_string())?;

        if response.status().is_success() || response.status().as_u16() == 409 {
            return Ok(());
        }

        Err(format!(
            "Qdrant collection setup failed: {}",
            response.status()
        ))
    }
}

#[async_trait]
impl VectorStore for QdrantVectorStore {
    async fn store(&self, embedding: &StoredChunkEmbedding) -> VectorStoreOutcome {
        let point_id = qdrant_point_id(embedding);

        if let Err(error_message) = self.ensure_collection(embedding.vector.len()).await {
            return VectorStoreOutcome::Failed {
                collection_name: self.collection_name.clone(),
                point_id,
                error_message,
            };
        }

        let url = match reqwest::Url::parse(&self.base_url).and_then(|base_url| {
            base_url.join(&format!(
                "/collections/{}/points?wait=true",
                self.collection_name
            ))
        }) {
            Ok(url) => url,
            Err(error) => {
                return VectorStoreOutcome::Failed {
                    collection_name: self.collection_name.clone(),
                    point_id,
                    error_message: error.to_string(),
                };
            }
        };

        let response = self
            .client
            .put(url)
            .json(&QdrantUpsertPointsRequest {
                points: vec![QdrantPoint {
                    id: point_id.clone(),
                    vector: embedding.vector.clone(),
                    payload: QdrantPayload {
                        result_rank: embedding.result_rank,
                        chunk_index: embedding.chunk_index,
                        model: embedding.model.clone(),
                    },
                }],
            })
            .send()
            .await;

        match response {
            Ok(response) if response.status().is_success() => VectorStoreOutcome::Stored {
                collection_name: self.collection_name.clone(),
                point_id,
            },
            Ok(response) => VectorStoreOutcome::Failed {
                collection_name: self.collection_name.clone(),
                point_id,
                error_message: format!("Qdrant point upsert failed: {}", response.status()),
            },
            Err(error) => VectorStoreOutcome::Failed {
                collection_name: self.collection_name.clone(),
                point_id,
                error_message: error.to_string(),
            },
        }
    }

    async fn retrieve(
        &self,
        query_embedding: &StoredChunkEmbedding,
        limit: usize,
    ) -> VectorRetrievalOutcome {
        let url = match reqwest::Url::parse(&self.base_url).and_then(|base_url| {
            base_url.join(&format!(
                "/collections/{}/points/query",
                self.collection_name
            ))
        }) {
            Ok(url) => url,
            Err(error) => {
                return VectorRetrievalOutcome::Failed {
                    error_message: error.to_string(),
                };
            }
        };

        let response = self
            .client
            .post(url)
            .json(&QdrantQueryPointsRequest {
                query: query_embedding.vector.clone(),
                limit,
                with_payload: false,
                with_vector: false,
            })
            .send()
            .await;

        let response = match response {
            Ok(response) => response,
            Err(error) => {
                return VectorRetrievalOutcome::Failed {
                    error_message: error.to_string(),
                };
            }
        };

        if !response.status().is_success() {
            return VectorRetrievalOutcome::Failed {
                error_message: format!("Qdrant point query failed: {}", response.status()),
            };
        }

        match response.json::<QdrantQueryPointsResponse>().await {
            Ok(body) => VectorRetrievalOutcome::Retrieved {
                hits: body
                    .result
                    .points
                    .into_iter()
                    .map(|point| VectorSearchHit {
                        collection_name: self.collection_name.clone(),
                        point_id: qdrant_point_id_value_to_string(point.id),
                        score: point.score,
                    })
                    .collect(),
            },
            Err(error) => VectorRetrievalOutcome::Failed {
                error_message: error.to_string(),
            },
        }
    }
}

fn qdrant_point_id(embedding: &StoredChunkEmbedding) -> String {
    use std::{
        collections::hash_map::DefaultHasher,
        hash::{Hash, Hasher},
    };

    let mut hasher = DefaultHasher::new();
    embedding.result_rank.hash(&mut hasher);
    embedding.chunk_index.hash(&mut hasher);
    embedding.model.hash(&mut hasher);
    for value in &embedding.vector {
        value.to_bits().hash(&mut hasher);
    }

    format!(
        "00000000-0000-0000-0000-{:012x}",
        hasher.finish() & 0xffffffffffff
    )
}

#[derive(Serialize)]
struct QdrantCreateCollectionRequest {
    vectors: QdrantVectorConfig,
}

#[derive(Serialize)]
struct QdrantVectorConfig {
    size: usize,
    distance: &'static str,
}

#[derive(Serialize)]
struct QdrantUpsertPointsRequest {
    points: Vec<QdrantPoint>,
}

#[derive(Serialize)]
struct QdrantQueryPointsRequest {
    query: Vec<f32>,
    limit: usize,
    with_payload: bool,
    with_vector: bool,
}

#[derive(Deserialize)]
struct QdrantQueryPointsResponse {
    result: QdrantQueryResult,
}

#[derive(Deserialize)]
struct QdrantQueryResult {
    points: Vec<QdrantScoredPoint>,
}

#[derive(Deserialize)]
struct QdrantScoredPoint {
    id: QdrantPointId,
    score: f32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum QdrantPointId {
    String(String),
    Number(u64),
}

fn qdrant_point_id_value_to_string(value: QdrantPointId) -> String {
    match value {
        QdrantPointId::String(value) => value,
        QdrantPointId::Number(value) => value.to_string(),
    }
}

#[derive(Serialize)]
struct QdrantPoint {
    id: String,
    vector: Vec<f32>,
    payload: QdrantPayload,
}

#[derive(Serialize)]
struct QdrantPayload {
    result_rank: i32,
    chunk_index: i32,
    model: String,
}

struct PostgresResearchRepository {
    pool: PgPool,
}

#[async_trait]
impl ResearchRepository for PostgresResearchRepository {
    async fn store_search_results(
        &self,
        question: &str,
        results: &[StoredSearchResult],
        sources: &[StoredSourceContent],
        chunks: &[StoredSourceChunk],
        embeddings: &[StoredChunkEmbedding],
        vectors: &[StoredVectorRecord],
    ) -> Result<(), RepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(|_| RepositoryError)?;
        let research_request_id: i64 =
            sqlx::query_scalar("INSERT INTO research_requests (question) VALUES ($1) RETURNING id")
                .bind(question)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|_| RepositoryError)?;

        for result in results {
            let search_result_id: i64 = sqlx::query_scalar(
                "INSERT INTO search_results \
                (research_request_id, result_rank, title, url, snippet) \
                VALUES ($1, $2, $3, $4, $5) \
                RETURNING id",
            )
            .bind(research_request_id)
            .bind(result.rank)
            .bind(&result.title)
            .bind(&result.url)
            .bind(&result.snippet)
            .fetch_one(&mut *transaction)
            .await
            .map_err(|_| RepositoryError)?;

            if let Some(source) = sources
                .iter()
                .find(|source| source.result_rank == result.rank)
            {
                let source_content_id: i64 = sqlx::query_scalar(
                    "INSERT INTO source_contents \
                    (search_result_id, url, title, content, fetch_status, error_message) \
                    VALUES ($1, $2, $3, $4, $5, $6) \
                    RETURNING id",
                )
                .bind(search_result_id)
                .bind(&source.url)
                .bind(&source.title)
                .bind(&source.content)
                .bind(source.status.as_str())
                .bind(&source.error_message)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|_| RepositoryError)?;

                for chunk in chunks
                    .iter()
                    .filter(|chunk| chunk.result_rank == result.rank)
                {
                    let source_chunk_id: i64 = sqlx::query_scalar(
                        "INSERT INTO source_chunks \
                        (source_content_id, chunk_index, content, character_count) \
                        VALUES ($1, $2, $3, $4) \
                        RETURNING id",
                    )
                    .bind(source_content_id)
                    .bind(chunk.chunk_index)
                    .bind(&chunk.content)
                    .bind(chunk.character_count)
                    .fetch_one(&mut *transaction)
                    .await
                    .map_err(|_| RepositoryError)?;

                    if let Some(embedding) = embeddings.iter().find(|embedding| {
                        embedding.result_rank == result.rank
                            && embedding.chunk_index == chunk.chunk_index
                    }) {
                        let chunk_embedding_id: i64 = sqlx::query_scalar(
                            "INSERT INTO chunk_embeddings \
                            (source_chunk_id, model, dimensions, vector, embedding_status, error_message) \
                            VALUES ($1, $2, $3, $4, $5, $6) \
                            RETURNING id",
                        )
                        .bind(source_chunk_id)
                        .bind(&embedding.model)
                        .bind(embedding.dimensions)
                        .bind(&embedding.vector)
                        .bind(embedding.status.as_str())
                        .bind(&embedding.error_message)
                        .fetch_one(&mut *transaction)
                        .await
                        .map_err(|_| RepositoryError)?;

                        if let Some(vector) = vectors.iter().find(|vector| {
                            vector.result_rank == result.rank
                                && vector.chunk_index == chunk.chunk_index
                        }) {
                            sqlx::query(
                                "INSERT INTO vector_storage_records \
                                (chunk_embedding_id, collection_name, point_id, storage_status, error_message) \
                                VALUES ($1, $2, $3, $4, $5)",
                            )
                            .bind(chunk_embedding_id)
                            .bind(&vector.collection_name)
                            .bind(&vector.point_id)
                            .bind(vector.status.as_str())
                            .bind(&vector.error_message)
                            .execute(&mut *transaction)
                            .await
                            .map_err(|_| RepositoryError)?;
                        }
                    }
                }
            }
        }

        transaction.commit().await.map_err(|_| RepositoryError)?;

        Ok(())
    }

    async fn find_retrieved_chunks(
        &self,
        hits: &[VectorSearchHit],
    ) -> Result<Vec<RetrievedChunk>, RepositoryError> {
        if hits.is_empty() {
            return Ok(Vec::new());
        }

        let point_ids = hits
            .iter()
            .map(|hit| hit.point_id.clone())
            .collect::<Vec<_>>();
        let collection_names = hits
            .iter()
            .map(|hit| hit.collection_name.clone())
            .collect::<Vec<_>>();

        let rows = sqlx::query_as::<_, RetrievedChunkRow>(
            "SELECT DISTINCT ON (vector_storage_records.collection_name, vector_storage_records.point_id) \
            vector_storage_records.collection_name, \
            vector_storage_records.point_id, \
            source_contents.title, \
            source_contents.url, \
            source_chunks.chunk_index, \
            source_chunks.content \
            FROM vector_storage_records \
            JOIN chunk_embeddings ON chunk_embeddings.id = vector_storage_records.chunk_embedding_id \
            JOIN source_chunks ON source_chunks.id = chunk_embeddings.source_chunk_id \
            JOIN source_contents ON source_contents.id = source_chunks.source_content_id \
            WHERE vector_storage_records.storage_status = 'stored' \
            AND vector_storage_records.point_id = ANY($1) \
            AND vector_storage_records.collection_name = ANY($2) \
            ORDER BY vector_storage_records.collection_name, vector_storage_records.point_id, vector_storage_records.created_at DESC",
        )
        .bind(&point_ids)
        .bind(&collection_names)
        .fetch_all(&self.pool)
        .await
        .map_err(|_| RepositoryError)?;

        let hit_lookup = hits
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                (
                    (hit.collection_name.clone(), hit.point_id.clone()),
                    (index, hit.score),
                )
            })
            .collect::<HashMap<_, _>>();

        let mut chunks = rows
            .into_iter()
            .filter_map(|row| {
                let (order, score) = hit_lookup
                    .get(&(row.collection_name, row.point_id))
                    .copied()?;

                Some((
                    order,
                    RetrievedChunk {
                        title: row.title,
                        url: row.url,
                        chunk_index: row.chunk_index,
                        content: row.content,
                        score,
                    },
                ))
            })
            .collect::<Vec<_>>();

        chunks.sort_by_key(|(order, _)| *order);

        Ok(chunks.into_iter().map(|(_, chunk)| chunk).collect())
    }
}

#[derive(sqlx::FromRow)]
struct RetrievedChunkRow {
    collection_name: String,
    point_id: String,
    title: String,
    url: String,
    chunk_index: i32,
    content: String,
}

fn local_frontend_cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin([
            HeaderValue::from_static("http://localhost:3000"),
            HeaderValue::from_static("http://127.0.0.1:3000"),
        ])
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE])
}

#[cfg(test)]
mod tests {
    use super::{chunk_text, deterministic_embedding, extract_readable_text, extract_title};

    #[test]
    fn extracts_title_and_decodes_basic_entities() {
        assert_eq!(
            extract_title("<html><head><title>Research &amp; AI</title></head></html>"),
            Some("Research & AI".to_owned())
        );
    }

    #[test]
    fn extracts_readable_text_without_script_and_style_content() {
        let html = r#"
            <html>
                <head>
                    <style>.hidden { display: none; }</style>
                    <script>window.secret = "ignore me";</script>
                </head>
                <body>
                    <h1>Local-first AI</h1>
                    <p>Evidence &amp; citations matter.</p>
                </body>
            </html>
        "#;

        assert_eq!(
            extract_readable_text(html),
            "Local-first AI Evidence & citations matter."
        );
    }

    #[test]
    fn chunks_text_without_exceeding_target_when_possible() {
        assert_eq!(
            chunk_text("Alpha beta gamma delta", 12),
            vec!["Alpha beta".to_owned(), "gamma delta".to_owned()]
        );
    }

    #[test]
    fn deterministic_embedding_has_stable_dimensions_and_unit_magnitude() {
        let embedding = deterministic_embedding("local research");
        let magnitude = embedding
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            .sqrt();

        assert_eq!(embedding.len(), 8);
        assert!((magnitude - 1.0).abs() < 0.0001);
    }
}
