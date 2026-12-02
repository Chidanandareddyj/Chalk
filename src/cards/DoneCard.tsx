import { useEffect, useRef, useState } from "react";
import type { DonePayload } from "../window";
import { formatBytes } from "../lib/format";
import { copyOutput, dismiss, openOutput, showInExplorer, undoJob } from "../lib/ipc";

export function DoneCard({ job }: { job: DonePayload }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    return () => {
      if (timer.current) clearTimeout(timer.current);
    };
  }, []);

  const onCopy = async () => {
    await copyOutput(job.primaryOutputPath);
    setCopied(true);
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div className="card papercard done-card">
      <div className="done-top">
        <span className="fr done-word">Done.</span>
        {job.badge !== null && <span className="done-badge mono">{job.badge}</span>}
        <button
          type="button"
          className="done-close"
          aria-label="Dismiss"
          onClick={() => void dismiss()}
        >
          ✕
        </button>
      </div>
      <div className="mono done-name">{job.outputName}</div>
      <div className="ui done-source">{job.sourceLabel}</div>
      <div className="done-sizes">
        <span className="mono old-size">
          {formatBytes(job.oldSizeBytes)}
          <svg className="strike" viewBox="0 0 82 8" preserveAspectRatio="none" aria-hidden="true">
            <path
              d="M1,5 Q40,1 80,4"
              stroke="var(--pink)"
              strokeWidth="3"
              fill="none"
              strokeLinecap="round"
            />
          </svg>
        </span>
        <span className="ui arrow">→</span>
        <span className="mono new-size">{formatBytes(job.newSizeBytes)}</span>
      </div>
      <div className="done-actions">
        <button
          type="button"
          className="pill pill-primary"
          onClick={() => void openOutput(job.primaryOutputPath)}
        >
          Open
        </button>
        <button
          type="button"
          className="pill"
          onClick={() => void showInExplorer(job.primaryOutputPath)}
        >
          Show in Explorer
        </button>
        <button type="button" className="pill" onClick={() => void onCopy()}>
          {copied ? "Copied" : "Copy"}
        </button>
        <button type="button" className="pill" onClick={() => void undoJob(job.jobId)}>
          Undo
        </button>
      </div>
    </div>
  );
}
