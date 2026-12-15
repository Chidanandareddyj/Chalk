import { useCardAction } from "../lib/useCardAction";
import type { ErrorPayload } from "../window";
import { formatElapsed } from "../lib/format";
import { dismiss, showInExplorer, tryAgain } from "../lib/ipc";

export function ErrorCard({ job }: { job: ErrorPayload }) {
  const { run, busy, problem } = useCardAction();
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
          disabled={busy}
          onClick={() => run(() => tryAgain(job.jobId), "Couldn’t restart. Drop the file again.", true)}
        >
          Try again
        </button>
        <button
          type="button"
          className="ui btn-ghost"
          disabled={busy}
          onClick={() => run(() => showInExplorer(job.originalPath), "Couldn’t show the file in Explorer.")}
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
      {problem && <div className="ask-problem" role="alert">{problem}</div>}
    </div>
  );
}
