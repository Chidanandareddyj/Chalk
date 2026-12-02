import type { ErrorPayload } from "../window";
import { formatElapsed } from "../lib/format";
import { dismiss, showInExplorer, tryAgain } from "../lib/ipc";

export function ErrorCard({ job }: { job: ErrorPayload }) {
  return (
    <div className="card slatecard error-card">
      <div className="row-between">
        <span className="lab lab-pink">● Didn't finish</span>
        <span className="mono elapsed muted">{formatElapsed(job.elapsedMs)}</span>
      </div>
      <div className="ui title">{job.title}</div>
      <div className="ui error-body">{job.body}</div>
      <div className="mono error-meta">{job.meta}</div>
      <div className="error-actions">
        <button
          type="button"
          className="ui btn-err-primary"
          onClick={() => void tryAgain(job.jobId)}
        >
          Try again
        </button>
        <button
          type="button"
          className="ui btn-ghost"
          onClick={() => void showInExplorer(job.originalPath)}
        >
          Show file
        </button>
        <button
          type="button"
          className="ui btn-quiet"
          onClick={() => void dismiss()}
        >
          Dismiss
        </button>
      </div>
    </div>
  );
}
