import { useState } from "react";
import type { useActions } from "../actions";
import { Note, When } from "./Fields";
import { Sheet } from "./Sheet";

export function PastSleepSheet({
  open,
  onClose,
  actions,
}: {
  open: boolean;
  onClose: () => void;
  actions: ReturnType<typeof useActions>;
}) {
  // Mounted per opening, so the last sleep's times and note don't come back.
  return (
    <Sheet open={open} onClose={onClose} title="Add past sleep">
      {open && <PastSleepForm onClose={onClose} actions={actions} />}
    </Sheet>
  );
}

function PastSleepForm({
  onClose,
  actions,
}: {
  onClose: () => void;
  actions: ReturnType<typeof useActions>;
}) {
  const [now] = useState(() => Date.now());
  const [start, setStart] = useState(() =>
    new Date(now - 90 * 60_000).toISOString(),
  );
  const [end, setEnd] = useState(() =>
    new Date(now - 10 * 60_000).toISOString(),
  );
  const [note, setNote] = useState("");
  const future = Date.parse(end) > now + 5 * 60_000;
  const bad = end < start || future;
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault();
        if (bad) return;
        void actions.pastSleep({ started_at: start, ended_at: end, note });
        onClose();
      }}
    >
      <When label="Fell asleep" value={start} onChange={setStart} />
      <When label="Woke up" value={end} onChange={setEnd} />
      {end < start && <p className="error">Waking is before falling asleep.</p>}
      {future && <p className="error">Waking can’t be in the future.</p>}
      <Note value={note} onChange={setNote} />
      <button type="submit" className="primary" disabled={bad}>
        Save sleep
      </button>
    </form>
  );
}
