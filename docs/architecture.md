# Architecture

## Simple Explanation

Cognis has several parts that work together.

The frontend lets the user ask questions. The backend coordinates the work. Search and scraping gather sources. Storage keeps useful information. Retrieval finds evidence. The AI model writes the answer.

## Technical Explanation

Cognis is planned as a local-first multi-service system.

```mermaid
flowchart LR
  User["User"]
  Frontend["Next.js frontend"]
  Backend["Rust Axum API"]
  Search["SearXNG"]
  Scraper["Scraper"]
  Postgres["PostgreSQL"]
  ML["FastAPI ML service"]
  Qdrant["Qdrant"]
  Ollama["Ollama"]

  User --> Frontend
  Frontend --> Backend
  Backend --> Search
  Backend --> Postgres
  Search --> Scraper
  Scraper --> Postgres
  Backend --> ML
  ML --> Qdrant
  Backend --> Qdrant
  Backend --> Ollama
  Ollama --> Backend
  Backend --> Frontend
```

## Component Responsibilities

- Frontend: user interface and streamed answer display.
- Backend: request handling, orchestration, persistence coordination, and streaming.
- ML service: embeddings and model-support workflows.
- PostgreSQL: durable relational data.
- Qdrant: vector similarity search.
- SearXNG: self-hosted web search.
- Ollama: local model inference.
- Docker: local service orchestration.

## Request Flow

Simple: the user asks a question, Cognis finds sources, reads them, retrieves evidence, and writes an answer with citations.

Technical:

1. The frontend sends a research question to the backend.
2. The backend queries search providers.
3. The system scrapes useful pages.
4. Extracted source content is stored.
5. The ML service creates embeddings.
6. Qdrant stores searchable vectors.
7. The backend retrieves relevant evidence.
8. The model writes an answer using the evidence.
9. The backend streams the answer and citations to the frontend.

## Current Database Schema

- `research_requests`: one row per submitted question.
- `search_results`: title, URL, snippet, and rank for each result returned for a research request.
- `source_contents`: fetched source text, title, URL, fetch status, and fetch error if the page could not be fetched.
- `source_chunks`: ordered chunks of fetched source text for future retrieval.
- `chunk_embeddings`: generated vector records for source chunks, including status and errors.
- `vector_storage_records`: Qdrant collection, point ID, storage status, and storage errors for embeddings.

## Current Implementation Status

The backend foundation has been started with a Rust Axum service.

The frontend foundation has been started with a Next.js app.

Implemented:

- `GET /health` returns `{ "status": "ok" }`.
- `POST /research` accepts a research question and returns search results.
- `POST /research` also returns retrieved chunks when vector retrieval finds matches.
- the frontend renders a research question input.
- the frontend shows whether the backend health endpoint is reachable.
- the frontend can submit a research question to `POST /research`.
- the backend can query local SearXNG and return basic search results.
- the backend can store research questions and search result metadata in PostgreSQL.
- the backend can fetch search result pages and store extracted source text.
- the backend can split extracted source text into ordered chunks.
- the backend can generate and store deterministic development embeddings for source chunks.
- the backend can store generated chunk vectors in local Qdrant.
- the backend can retrieve relevant chunks from local Qdrant.
- the frontend can display returned search result titles, URLs, and snippets.
- the frontend can display retrieved chunk excerpts.

Not implemented yet:

- AI answer generation
