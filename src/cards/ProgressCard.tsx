import type { ProgressPayload } from "../window";
import { formatElapsed } from "../lib/format";
import { cancelJob } from "../lib/ipc";

export function ProgressCard({ job }: { job: ProgressPayload }) {
  const pct = job.percent;
  const fillEnd = pct === null ? 3 : 3 + (Math.min(100, Math.max(0, pct)) / 100) * 288;

  return (
    <div className="card slatecard progress-card">
      <div className="row-between">
        <span className="lab">
          Working · {job.nFiles === 1 ? "1 file" : `${job.nFiles} files`}
        </span>
        <span className="mono elapsed">{formatElapsed(job.elapsedMs)}</span>
      </div>
      <div className="ui title">{job.title}</div>
      <div className="mono subtitle">{job.subtitle}</div>
      <svg
        className="bar"
        width="294"
        height="16"
        viewBox="0 0 294 16"
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        <path
          d="M3,8 L291,8"
          stroke="var(--chalk)"
          strokeOpacity="0.25"
          strokeWidth="8"
          strokeLinecap="round"
          fill="none"
        />
        {pct === null ? (
          <path
            className="bar-indet"
            d="M3,8 L120,8"
            stroke="var(--yellow)"
            strokeWidth="8"
            strokeLinecap="round"
            fill="none"
          />
        ) : (
          <path
            d={`M3,8 L${fillEnd},8`}
            stroke="var(--yellow)"
            strokeWidth="8"
            strokeLinecap="round"
            fill="none"
          />
        )}
      </svg>
      <div className="row-between">
        <span className="mono pct">{pct === null ? "Working…" : `${Math.round(pct)}%`}</span>
        <button
          type="button"
          className="ui btn-ghost"
          onClick={() => void cancelJob(job.jobId)}
        >
          Cancel
        </button>
      </div>
    </div>
  );
}
