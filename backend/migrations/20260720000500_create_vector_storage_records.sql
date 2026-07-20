CREATE TABLE vector_storage_records (
    id BIGSERIAL PRIMARY KEY,
    chunk_embedding_id BIGINT NOT NULL REFERENCES chunk_embeddings(id) ON DELETE CASCADE,
    collection_name TEXT NOT NULL,
    point_id TEXT NOT NULL,
    storage_status TEXT NOT NULL CHECK (storage_status IN ('stored', 'failed')),
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (chunk_embedding_id, collection_name)
);

CREATE INDEX vector_storage_records_chunk_embedding_id_idx
    ON vector_storage_records (chunk_embedding_id);

CREATE INDEX vector_storage_records_storage_status_idx
    ON vector_storage_records (storage_status);
