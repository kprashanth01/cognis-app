# Cognis

Cognis is a self-hosted, local-first AI research engine.

It is inspired by tools like Perplexity, but the goal is different: Cognis is built for privacy, experimentation, and learning how real AI research systems work.

## Simple Explanation

A user asks a question.

Cognis will eventually search the web, read useful sources, store what it found, retrieve relevant evidence, and write an answer with citations.

## Technical Explanation

Cognis will eventually be a multi-service system:

- Next.js frontend for the user interface.
- Rust + Axum backend for API orchestration.
- FastAPI ML service for embeddings and model workflows.
- PostgreSQL for relational data.
- Qdrant for vector search.
- SearXNG for local metasearch.
- Ollama for local model inference.
- Docker for local service orchestration.

## Engineering Workflow

Every feature starts as an issue.

The workflow is:

1. Issue
2. Planning
3. Architecture
4. Implementation
5. Testing
6. Documentation
7. Commit
8. Pull request
9. Merge

## Current Status

The project foundation documentation exists.

The backend foundation exists with a single health endpoint.

The frontend foundation exists with a research question input.

The frontend can show whether the backend health endpoint is reachable.

The frontend can submit a research question and show basic search results.

The backend can query local SearXNG and return basic search results.

The backend can store research questions and search result metadata in PostgreSQL.

The backend can fetch search result pages and store extracted source text.

The backend can split extracted source text into ordered chunks.

The backend can generate and store development embeddings for source chunks.

The backend can store generated chunk vectors in local Qdrant.

Learning notes can live in `notes/`, which is ignored by Git.

## Backend

Start local infrastructure:

```powershell
docker compose up -d postgres searxng qdrant
```

Local service URLs:

```text
PostgreSQL: postgres://cognis:cognis@127.0.0.1:5433/cognis?sslmode=disable
SearXNG: http://localhost:8888
Qdrant: http://localhost:6333
```

Optional backend configuration:

```powershell
$env:DATABASE_URL="postgres://cognis:cognis@127.0.0.1:5433/cognis?sslmode=disable"
```

Run the backend:

```powershell
cargo run --manifest-path backend/Cargo.toml
```

Check the health endpoint:

```powershell
curl http://127.0.0.1:4000/health
```

Expected response:

```json
{ "status": "ok" }
```

Submit a research request:

```powershell
curl -Method POST http://127.0.0.1:4000/research `
  -ContentType "application/json" `
  -Body '{ "question": "What is local-first AI?" }'
```

Expected response:

```json
{
  "status": "searched",
  "question": "What is local-first AI?",
  "message": "Search completed.",
  "retrieval_status": "retrieved",
  "results": [
    {
      "title": "Example result",
      "url": "https://example.com",
      "snippet": "Example search result snippet."
    }
  ],
  "retrieved_chunks": [
    {
      "title": "Example result",
      "url": "https://example.com",
      "chunk_index": 0,
      "content": "Example retrieved source chunk.",
      "score": 0.83
    }
  ]
}
```

Run backend tests:

```powershell
cargo test --manifest-path backend/Cargo.toml
```

## Frontend

Install frontend dependencies:

```powershell
cd frontend
npm install
```

Run the frontend:

```powershell
cd frontend
npm run dev
```

Optional frontend configuration:

```powershell
copy .env.example .env.local
```

The default backend URL is:

```text
http://127.0.0.1:4000
```

Open:

```text
http://localhost:3000
```

Run frontend checks:

```powershell
cd frontend
npm run typecheck
npm run build
```

## Run Both Services

Terminal 1:

```powershell
docker compose up -d postgres searxng qdrant
```

Terminal 2:

```powershell
cargo run --manifest-path backend/Cargo.toml
```

Terminal 3:

```powershell
cd frontend
npm run dev
```

Then open:

```text
http://localhost:3000
```

The frontend should show `Backend connected` when the backend is running.

Type a question and submit it. The frontend should show search results and relevant chunks when retrieval finds matches.

The backend should also store pipeline records in PostgreSQL, store generated vectors in Qdrant, and retrieve relevant chunks from Qdrant.

## Learning Goal

This project is designed to teach system design, full-stack engineering, AI orchestration, retrieval-augmented generation, local-first infrastructure, and professional software workflow.
