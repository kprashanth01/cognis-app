CREATE TABLE source_chunks (
    id BIGSERIAL PRIMARY KEY,
    source_content_id BIGINT NOT NULL REFERENCES source_contents(id) ON DELETE CASCADE,
    chunk_index INTEGER NOT NULL,
    content TEXT NOT NULL,
    character_count INTEGER NOT NULL CHECK (character_count > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (source_content_id, chunk_index)
);

CREATE INDEX source_chunks_source_content_id_idx
    ON source_chunks (source_content_id);
