use std::{env, sync::Arc};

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
pub trait ResearchRepository: Send + Sync {
    async fn store_search_results(
        &self,
        question: &str,
        results: &[StoredSearchResult],
    ) -> Result<(), RepositoryError>;
}

#[derive(Clone)]
struct AppState {
    search_provider: Arc<dyn SearchProvider>,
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
    let database_url = env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://cognis:cognis@127.0.0.1:5433/cognis".to_owned());
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    Ok(app_with_dependencies(
        SearxngSearchProvider::from_env(),
        PostgresResearchRepository { pool },
    ))
}

pub fn app_with_search_provider(search_provider: impl SearchProvider + 'static) -> Router {
    app_with_dependencies(search_provider, NoopResearchRepository)
}

pub fn app_with_dependencies(
    search_provider: impl SearchProvider + 'static,
    research_repository: impl ResearchRepository + 'static,
) -> Router {
    let state = AppState {
        search_provider: Arc::new(search_provider),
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

    state
        .research_repository
        .store_search_results(question, &stored_results)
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

struct NoopResearchRepository;

#[async_trait]
impl ResearchRepository for NoopResearchRepository {
    async fn store_search_results(
        &self,
        _question: &str,
        _results: &[StoredSearchResult],
    ) -> Result<(), RepositoryError> {
        Ok(())
    }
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
    ) -> Result<(), RepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(|_| RepositoryError)?;
        let research_request_id: i64 =
            sqlx::query_scalar("INSERT INTO research_requests (question) VALUES ($1) RETURNING id")
                .bind(question)
                .fetch_one(&mut *transaction)
                .await
                .map_err(|_| RepositoryError)?;

        for result in results {
            sqlx::query(
                "INSERT INTO search_results \
                (research_request_id, result_rank, title, url, snippet) \
                VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(research_request_id)
            .bind(result.rank)
            .bind(&result.title)
            .bind(&result.url)
            .bind(&result.snippet)
            .execute(&mut *transaction)
            .await
            .map_err(|_| RepositoryError)?;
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
