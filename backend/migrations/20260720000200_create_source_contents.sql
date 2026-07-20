CREATE TABLE source_contents (
    id BIGSERIAL PRIMARY KEY,
    search_result_id BIGINT NOT NULL REFERENCES search_results(id) ON DELETE CASCADE,
    url TEXT NOT NULL,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    fetch_status TEXT NOT NULL CHECK (fetch_status IN ('fetched', 'failed')),
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX source_contents_search_result_id_idx
    ON source_contents (search_result_id);

CREATE INDEX source_contents_fetch_status_idx
    ON source_contents (fetch_status);
