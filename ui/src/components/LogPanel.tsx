import { useEffect, useMemo, useRef, useState } from 'react';
import type { LogEntryDto } from '../generated/LogEntryDto';
import type { LogDto } from '../generated/LogDto';

interface Props {
  read: (after: number) => Promise<LogDto>;
  onClose: () => void;
}

const LEVELS = ['debug', 'info', 'warn', 'error'] as const;
const MAX_KEPT = 5000;

/** Live tail of the redacted backend log (newest at the bottom). Text only. */
export function LogPanel({ read, onClose }: Props) {
  const [entries, setEntries] = useState<LogEntryDto[]>([]);
  const [level, setLevel] = useState<(typeof LEVELS)[number]>('info');
  const [query, setQuery] = useState('');
  const [clearedAt, setClearedAt] = useState(0);
  const last = useRef(0);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let alive = true;
    const poll = () => {
      read(last.current).then(
        (r) => {
          if (!alive || r.entries.length === 0) return;
          last.current = r.entries[r.entries.length - 1]?.seq ?? last.current;
          setEntries((prev) => [...prev, ...r.entries].slice(-MAX_KEPT));
        },
        () => {},
      );
    };
    poll();
    const t = setInterval(poll, 1000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [read]);

  const shown = useMemo(() => {
    const min = LEVELS.indexOf(level);
    const q = query.trim().toLowerCase();
    return entries.filter(
      (e) =>
        e.seq > clearedAt &&
        LEVELS.indexOf(e.level as (typeof LEVELS)[number]) >= min &&
        (q === '' || `${e.source} ${e.text}`.toLowerCase().includes(q)),
    );
  }, [entries, level, query, clearedAt]);

  useEffect(() => {
    end.current?.scrollIntoView?.({ block: 'end' });
  }, [shown.length]);

  const line = (e: LogEntryDto) => `${e.time} ${e.level.toUpperCase()} [${e.source}] ${e.text}`;

  return (
    <section className="log-panel" role="dialog" aria-label="Log">
      <div className="log-toolbar">
        <strong>Log</strong>
        <label>
          Level{' '}
          <select
            value={level}
            onChange={(e) => setLevel(e.target.value as (typeof LEVELS)[number])}
          >
            {LEVELS.map((l) => (
              <option key={l} value={l}>
                {l}
              </option>
            ))}
          </select>
        </label>
        <label>
          Search <input type="search" value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <button
          type="button"
          onClick={() => void navigator.clipboard?.writeText(shown.map(line).join('\n'))}
        >
          Copy all
        </button>
        <button type="button" onClick={() => setClearedAt(last.current)}>
          Clear view
        </button>
        <button type="button" onClick={onClose}>
          Close log
        </button>
      </div>
      <div className="log-body" data-testid="log-body">
        {shown.length === 0 && <p>No entries.</p>}
        {shown.map((e) => (
          <div key={e.seq} className={`log-line log-${e.level}`}>
            {line(e)}
          </div>
        ))}
        <div ref={end} />
      </div>
    </section>
  );
}
