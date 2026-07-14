"use client";

import { useEffect, useState } from "react";

type BackendStatus = "checking" | "connected" | "unavailable";

type HealthResponse = {
  status: string;
};

const backendUrl =
  process.env.NEXT_PUBLIC_BACKEND_URL ?? "http://127.0.0.1:4000";

export function BackendStatusCard() {
  const [status, setStatus] = useState<BackendStatus>("checking");

  useEffect(() => {
    let isCurrent = true;

    async function checkBackend() {
      setStatus("checking");

      try {
        const response = await fetch(new URL("/health", backendUrl), {
          cache: "no-store"
        });

        if (!response.ok) {
          throw new Error(`Backend returned ${response.status}`);
        }

        const body = (await response.json()) as HealthResponse;

        if (isCurrent) {
          setStatus(body.status === "ok" ? "connected" : "unavailable");
        }
      } catch {
        if (isCurrent) {
          setStatus("unavailable");
        }
      }
    }

    void checkBackend();

    return () => {
      isCurrent = false;
    };
  }, []);

  const content = statusContent[status];

  return (
    <section className={`backend-status backend-status-${status}`}>
      <div>
        <p className="backend-status-label">Backend status</p>
        <p className="backend-status-title">{content.title}</p>
      </div>
      <span>{content.detail}</span>
    </section>
  );
}

const statusContent: Record<
  BackendStatus,
  {
    title: string;
    detail: string;
  }
> = {
  checking: {
    title: "Checking connection",
    detail: "Calling /health"
  },
  connected: {
    title: "Backend connected",
    detail: "Axum is running"
  },
  unavailable: {
    title: "Backend unavailable",
    detail: "Start the backend"
  }
};
