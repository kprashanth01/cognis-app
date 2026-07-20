import assert from "node:assert/strict";
import { test } from "node:test";
import { submitResearchQuestion } from "./research-api";

test("submitResearchQuestion sends a trimmed question to the backend", async () => {
  const calls: Array<{ url: string; init?: RequestInit }> = [];

  const result = await submitResearchQuestion(
    "  What is local-first AI?  ",
    async (url, init) => {
      calls.push({ url: url.toString(), init });

      return new Response(
        JSON.stringify({
          status: "searched",
          question: "What is local-first AI?",
          message: "Search completed.",
          retrieval_status: "retrieved",
          results: [
            {
              title: "Local-first software",
              url: "https://example.com/local-first",
              snippet: "Local-first apps keep useful data close to the user."
            }
          ],
          retrieved_chunks: []
        }),
        {
          status: 200,
          headers: { "content-type": "application/json" }
        }
      );
    }
  );

  assert.deepEqual(result, {
    ok: true,
    data: {
      status: "searched",
      question: "What is local-first AI?",
      message: "Search completed.",
      retrieval_status: "retrieved",
      results: [
        {
          title: "Local-first software",
          url: "https://example.com/local-first",
          snippet: "Local-first apps keep useful data close to the user."
        }
      ],
      retrieved_chunks: []
    }
  });
  const request = calls[0];
  assert.ok(request);

  const headers = new Headers(request.init?.headers);

  assert.equal(request.url, "http://127.0.0.1:4000/research");
  assert.equal(request.init?.method, "POST");
  assert.equal(headers.get("content-type"), "application/json");
  assert.equal(request.init?.body, '{"question":"What is local-first AI?"}');
});

test("submitResearchQuestion rejects empty questions before calling the backend", async () => {
  let called = false;

  const result = await submitResearchQuestion("   ", async () => {
    called = true;
    return new Response();
  });

  assert.deepEqual(result, {
    ok: false,
    error: "Question must not be empty."
  });
  assert.equal(called, false);
});

test("submitResearchQuestion returns backend validation errors", async () => {
  const result = await submitResearchQuestion("question", async () => {
    return new Response(
      JSON.stringify({
        error: "question_required",
        message: "Question must not be empty."
      }),
      {
        status: 400,
        headers: { "content-type": "application/json" }
      }
    );
  });

  assert.deepEqual(result, {
    ok: false,
    error: "Question must not be empty."
  });
});

test("submitResearchQuestion handles unavailable backend", async () => {
  const result = await submitResearchQuestion("question", async () => {
    throw new Error("connection refused");
  });

  assert.deepEqual(result, {
    ok: false,
    error: "Backend is unavailable. Start the backend and try again."
  });
});
