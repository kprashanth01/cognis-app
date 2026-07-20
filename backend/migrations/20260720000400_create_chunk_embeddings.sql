CREATE TABLE chunk_embeddings (
    id BIGSERIAL PRIMARY KEY,
    source_chunk_id BIGINT NOT NULL REFERENCES source_chunks(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    dimensions INTEGER NOT NULL CHECK (dimensions >= 0),
    vector REAL[] NOT NULL,
    embedding_status TEXT NOT NULL CHECK (embedding_status IN ('generated', 'failed')),
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX chunk_embeddings_source_chunk_id_idx
    ON chunk_embeddings (source_chunk_id);

CREATE INDEX chunk_embeddings_embedding_status_idx
    ON chunk_embeddings (embedding_status);
