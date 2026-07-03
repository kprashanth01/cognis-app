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

Issue 001 creates the project foundation documentation.

No application code has been implemented yet.

Learning notes can live in `notes/`, which is ignored by Git.

## Learning Goal

This project is designed to teach system design, full-stack engineering, AI orchestration, retrieval-augmented generation, local-first infrastructure, and professional software workflow.
