import { useEffect, useState } from "react";

const REPO = "https://github.com/Chidanandareddyj/Chalk";
const RELEASE = `${REPO}/releases/latest`;

function GitHubMark() {
  return (
    <svg width="18" height="18" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        fill="currentColor"
        d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.4 7.4 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z"
      />
    </svg>
  );
}

function DownloadIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d="M8 1.5v8.3m0 0 3.2-3.2M8 9.8 4.8 6.6M2 12.2v1.3c0 .6.4 1 1 1h10c.6 0 1-.4 1-1v-1.3"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export default function TopBar() {
  const [stars, setStars] = useState<number | null>(null);

  useEffect(() => {
    const controller = new AbortController();
    const cached = sessionStorage.getItem("chalk-stars");
    if (cached) {
      try {
        const parsed = JSON.parse(cached) as { count: number; at: number };
        if (Date.now() - parsed.at < 10 * 60 * 1000) {
          setStars(parsed.count);
          return () => controller.abort();
        }
      } catch {
        sessionStorage.removeItem("chalk-stars");
      }
    }

    fetch("https://api.github.com/repos/Chidanandareddyj/Chalk", {
      signal: controller.signal,
      headers: { Accept: "application/vnd.github+json" },
    })
      .then((response) => (response.ok ? response.json() : Promise.reject(new Error("GitHub API"))))
      .then((data: { stargazers_count?: number }) => {
        if (typeof data.stargazers_count === "number") {
          setStars(data.stargazers_count);
          sessionStorage.setItem(
            "chalk-stars",
            JSON.stringify({ count: data.stargazers_count, at: Date.now() }),
          );
        }
      })
      .catch(() => {
        /* No star count. The GitHub link still works. */
      });

    return () => controller.abort();
  }, []);

  return (
    <header className="topbar">
      <div className="container topbar-inner">
        <a className="brand" href="#top" aria-label="Chalk Windows, back to the top">
          <img src="/icon-192.png" width="30" height="30" alt="" />
          <span className="brand-name">Chalk</span>
          <span className="brand-note">Windows</span>
        </a>

        <nav className="topbar-actions" aria-label="Main">
          <a
            className="github-link"
            href={REPO}
            target="_blank"
            rel="noreferrer"
            aria-label={
              stars === null
                ? "GitHub"
                : `GitHub, ${stars.toLocaleString("en-US")} stars`
            }
          >
            <GitHubMark />
            <span className="github-word">GitHub</span>
            {stars !== null && (
              <span className="star-count" aria-hidden="true">
                <svg width="12" height="12" viewBox="0 0 12 12" focusable="false">
                  <path
                    fill="currentColor"
                    d="m6 .9 1.57 3.18 3.51.51-2.54 2.48.6 3.5L6 8.92l-3.14 1.65.6-3.5L.92 4.59l3.51-.51L6 .9Z"
                  />
                </svg>
                {stars.toLocaleString("en-US")}
              </span>
            )}
          </a>
          <a
            className="btn btn--primary topbar-cta"
            href={RELEASE}
            target="_blank"
            rel="noreferrer"
            aria-label="Download for Windows"
          >
            <DownloadIcon />
            <span className="topbar-cta-long">Download for Windows</span>
            <span className="topbar-cta-short" aria-hidden="true">
              Download
            </span>
          </a>
        </nav>
      </div>
    </header>
  );
}
