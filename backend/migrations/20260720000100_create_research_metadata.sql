CREATE TABLE research_requests (
    id BIGSERIAL PRIMARY KEY,
    question TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE search_results (
    id BIGSERIAL PRIMARY KEY,
    research_request_id BIGINT NOT NULL REFERENCES research_requests(id) ON DELETE CASCADE,
    result_rank INTEGER NOT NULL,
    title TEXT NOT NULL,
    url TEXT NOT NULL,
    snippet TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (research_request_id, result_rank)
);

CREATE INDEX search_results_research_request_id_idx
    ON search_results (research_request_id);

CREATE INDEX search_results_url_idx
    ON search_results (url);
