use std::{env, sync::Arc, time::Duration};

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
pub trait ResearchRepository: Send + Sync {
    async fn store_search_results(
        &self,
        question: &str,
        results: &[StoredSearchResult],
        sources: &[StoredSourceContent],
        chunks: &[StoredSourceChunk],
        embeddings: &[StoredChunkEmbedding],
    ) -> Result<(), RepositoryError>;
}

#[derive(Clone)]
struct AppState {
    search_provider: Arc<dyn SearchProvider>,
    source_fetcher: Arc<dyn SourceFetcher>,
    embedding_generator: Arc<dyn EmbeddingGenerator>,
    research_repository: Arc<dyn ResearchRepository>,
}

#[derive(Serialize)]
struct ResearchResponse {
    status: &'static str,
    question: String,
    message: &'static str,
    results: Vec<SearchResult>,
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
    ))
}

pub fn app_with_search_provider(search_provider: impl SearchProvider + 'static) -> Router {
    app_with_dependencies(
        search_provider,
        NoopResearchRepository,
        NoopSourceFetcher,
        DeterministicEmbeddingGenerator,
    )
}

pub fn app_with_dependencies(
    search_provider: impl SearchProvider + 'static,
    research_repository: impl ResearchRepository + 'static,
    source_fetcher: impl SourceFetcher + 'static,
    embedding_generator: impl EmbeddingGenerator + 'static,
) -> Router {
    let state = AppState {
        search_provider: Arc::new(search_provider),
        source_fetcher: Arc::new(source_fetcher),
        embedding_generator: Arc::new(embedding_generator),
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

    state
        .research_repository
        .store_search_results(question, &stored_results, &sources, &chunks, &embeddings)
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

    Ok(Json(ResearchResponse {
        status: "searched",
        question: question.to_owned(),
        message: "Search completed.",
        results,
    }))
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
    ) -> Result<(), RepositoryError> {
        Ok(())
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
                        sqlx::query(
                            "INSERT INTO chunk_embeddings \
                            (source_chunk_id, model, dimensions, vector, embedding_status, error_message) \
                            VALUES ($1, $2, $3, $4, $5, $6)",
                        )
                        .bind(source_chunk_id)
                        .bind(&embedding.model)
                        .bind(embedding.dimensions)
                        .bind(&embedding.vector)
                        .bind(embedding.status.as_str())
                        .bind(&embedding.error_message)
                        .execute(&mut *transaction)
                        .await
                        .map_err(|_| RepositoryError)?;
                    }
                }
            }
        }

        transaction.commit().await.map_err(|_| RepositoryError)?;

        Ok(())
    }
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
