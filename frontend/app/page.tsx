"use client";

import { FormEvent, useMemo, useState } from "react";

const exampleQuestions = [
  "What are the tradeoffs of local-first AI research tools?",
  "How does vector search help with cited answers?",
  "What should I learn before building a RAG system?"
];

export default function Home() {
  const [question, setQuestion] = useState("");
  const trimmedQuestion = question.trim();

  const characterCount = useMemo(() => question.length, [question]);

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
  }

  return (
    <main className="app-shell">
      <section className="workspace" aria-labelledby="page-title">
        <div className="workspace-header">
          <div>
            <p className="eyebrow">Cognis research workspace</p>
            <h1 id="page-title">Ask a research question</h1>
          </div>
          <div className="status-pill" aria-label="Frontend status">
            Frontend foundation
          </div>
        </div>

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
            <button type="submit" disabled={!trimmedQuestion}>
              Prepare question
            </button>
          </div>
        </form>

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
