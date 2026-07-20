"use client";

import { FormEvent, useMemo, useState } from "react";
import { BackendStatusCard } from "./components/backend-status";
import {
  ResearchResponse,
  submitResearchQuestion
} from "./lib/research-api";

const exampleQuestions = [
  "What are the tradeoffs of local-first AI research tools?",
  "How does vector search help with cited answers?",
  "What should I learn before building a RAG system?"
];

type SubmitState =
  | {
      status: "idle" | "submitting";
    }
  | {
      status: "success";
      response: ResearchResponse;
    }
  | {
      status: "error";
      message: string;
    };

export default function Home() {
  const [question, setQuestion] = useState("");
  const [submitState, setSubmitState] = useState<SubmitState>({
    status: "idle"
  });
  const trimmedQuestion = question.trim();

  const characterCount = useMemo(() => question.length, [question]);

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();

    setSubmitState({ status: "submitting" });

    const result = await submitResearchQuestion(question);

    if (result.ok) {
      setSubmitState({
        status: "success",
        response: result.data
      });
      return;
    }

    setSubmitState({
      status: "error",
      message: result.error
    });
  }

  return (
    <main className="app-shell">
      <section className="workspace" aria-labelledby="page-title">
        <div className="workspace-header">
          <div>
            <p className="eyebrow">Cognis research workspace</p>
            <h1 id="page-title">Ask a research question</h1>
          </div>
        </div>

        <BackendStatusCard />

        <form className="question-panel" onSubmit={handleSubmit}>
          <label htmlFor="research-question">Question</label>
          <textarea
            id="research-question"
            name="research-question"
            value={question}
            onChange={(event) => setQuestion(event.target.value)}
            placeholder="Ask something you want Cognis to research..."
            rows={6}
          />
          <div className="form-footer">
            <span>{characterCount} characters</span>
            <button
              type="submit"
              disabled={!trimmedQuestion || submitState.status === "submitting"}
            >
              {submitState.status === "submitting"
                ? "Submitting..."
                : "Submit question"}
            </button>
          </div>
        </form>

        {submitState.status === "success" ? (
          <section className="result-panel" aria-live="polite">
            <p className="result-label">Search results</p>
            <h2>{submitState.response.question}</h2>
            <p>{submitState.response.message}</p>
            {submitState.response.results.length > 0 ? (
              <div className="search-result-list">
                {submitState.response.results.map((result) => (
                  <article
                    className="search-result-card"
                    key={`${result.url}-${result.title}`}
                  >
                    <h3>
                      <a href={result.url} target="_blank" rel="noreferrer">
                        {result.title}
                      </a>
                    </h3>
                    <p className="search-result-url">{result.url}</p>
                    <p>{result.snippet || "No snippet returned."}</p>
                  </article>
                ))}
              </div>
            ) : (
              <p>No search results were returned.</p>
            )}

            {submitState.response.retrieved_chunks.length > 0 ? (
              <div className="retrieved-chunk-list">
                <p className="result-label">Relevant chunks</p>
                {submitState.response.retrieved_chunks.map((chunk) => (
                  <article
                    className="retrieved-chunk-card"
                    key={`${chunk.url}-${chunk.chunk_index}`}
                  >
                    <div className="retrieved-chunk-header">
                      <h3>
                        <a href={chunk.url} target="_blank" rel="noreferrer">
                          {chunk.title}
                        </a>
                      </h3>
                      <span>{chunk.score.toFixed(2)}</span>
                    </div>
                    <p className="search-result-url">{chunk.url}</p>
                    <p>{chunk.content}</p>
                  </article>
                ))}
              </div>
            ) : null}

            {submitState.response.retrieval_status === "failed" ? (
              <p className="retrieval-status">
                Vector retrieval unavailable for this request.
              </p>
            ) : null}
          </section>
        ) : null}

        {submitState.status === "error" ? (
          <section className="result-panel result-panel-error" aria-live="polite">
            <p className="result-label">Request failed</p>
            <h2>{submitState.message}</h2>
            <p>Check the question and make sure the backend is running.</p>
          </section>
        ) : null}

        <section className="examples" aria-labelledby="examples-title">
          <h2 id="examples-title">Example questions</h2>
          <div className="example-list">
            {exampleQuestions.map((example) => (
              <button
                key={example}
                type="button"
                onClick={() => setQuestion(example)}
              >
                {example}
              </button>
            ))}
          </div>
        </section>
      </section>
    </main>
  );
}
