import { useState } from "react";

/** Keep native diagnostics off the card. Retry is available after a failure. */
export function useCardAction() {
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const run = async (action: () => Promise<unknown>, failure: string, replacesCard = false) => {
    if (busy) return;
    setBusy(true);
    setProblem(null);
    try {
      await action();
      if (!replacesCard) setBusy(false);
    } catch {
      setProblem(failure);
      setBusy(false);
    }
  };

  return { run, busy, problem };
}
