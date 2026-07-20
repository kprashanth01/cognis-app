export type SearchResult = {
  title: string;
  url: string;
  snippet: string;
};

export type ResearchResponse = {
  status: "searched";
  question: string;
  message: string;
  results: SearchResult[];
};

export type ResearchResult =
  | {
      ok: true;
      data: ResearchResponse;
    }
  | {
      ok: false;
      error: string;
    };

type BackendErrorResponse = {
  message?: string;
};

type Fetcher = typeof fetch;

const backendUrl =
  process.env.NEXT_PUBLIC_BACKEND_URL ?? "http://127.0.0.1:4000";

export async function submitResearchQuestion(
  question: string,
  fetcher: Fetcher = fetch
): Promise<ResearchResult> {
  const trimmedQuestion = question.trim();

  if (!trimmedQuestion) {
    return {
      ok: false,
      error: "Question must not be empty."
    };
  }

  try {
    const response = await fetcher(new URL("/research", backendUrl), {
      method: "POST",
      headers: {
        "content-type": "application/json"
      },
      body: JSON.stringify({ question: trimmedQuestion })
    });

    const body = await response.json();

    if (!response.ok) {
      return {
        ok: false,
        error:
          (body as BackendErrorResponse).message ??
          "Research request failed. Try again."
      };
    }

    return {
      ok: true,
      data: body as ResearchResponse
    };
  } catch {
    return {
      ok: false,
      error: "Backend is unavailable. Start the backend and try again."
    };
  }
}
