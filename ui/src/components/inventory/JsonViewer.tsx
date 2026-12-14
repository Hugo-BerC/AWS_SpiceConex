import { useMemo, useState, type ReactNode } from 'react';
import { copyText, downloadText } from './inventoryModel';

/** A JSON value as parsed. */
type Json = null | boolean | number | string | Json[] | { [k: string]: Json };

const SECTIONS = [
  { id: 'metadata', label: 'Metadata' },
  { id: 'tags', label: 'Tags', key: 'tags' },
  { id: 'configuration', label: 'Configuration', key: 'configuration' },
  { id: 'supplementary', label: 'Supplementary', key: 'supplementaryConfiguration' },
  { id: 'relationships', label: 'Relationships', key: 'relationships' },
  { id: 'raw', label: 'Raw' },
] as const;
type SectionId = (typeof SECTIONS)[number]['id'];
const SECTION_KEYS: string[] = SECTIONS.flatMap((s) => ('key' in s ? [s.key] : []));

function isObj(v: Json): v is { [k: string]: Json } {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function size(v: Json): number {
  if (Array.isArray(v)) return v.length;
  if (isObj(v)) return Object.keys(v).length;
  return v === null ? 0 : 1;
}

/** Case-insensitive matches of `needle` in `text`, as text with `<mark>` around each match. */
export function highlight(text: string, needle: string): ReactNode {
  if (needle === '') return text;
  const lower = text.toLowerCase();
  const out: ReactNode[] = [];
  let at = 0;
  let i = lower.indexOf(needle);
  while (i !== -1) {
    if (i > at) out.push(text.slice(at, i));
    out.push(<mark key={i}>{text.slice(i, i + needle.length)}</mark>);
    at = i + needle.length;
    i = lower.indexOf(needle, at);
  }
  if (at < text.length) out.push(text.slice(at));
  return out;
}

function scalarText(v: Json): string {
  return typeof v === 'string' ? JSON.stringify(v) : String(v);
}

/** Number of keys and scalar values that contain `needle`. */
function countMatches(v: Json, needle: string): number {
  if (needle === '') return 0;
  if (Array.isArray(v)) return v.reduce<number>((n, x) => n + countMatches(x, needle), 0);
  if (isObj(v))
    return Object.entries(v).reduce<number>(
      (n, [k, x]) => n + (k.toLowerCase().includes(needle) ? 1 : 0) + countMatches(x, needle),
      0,
    );
  return scalarText(v).toLowerCase().includes(needle) ? 1 : 0;
}

function Scalar({ value, needle }: { value: Json; needle: string }) {
  const kind =
    value === null
      ? 'null'
      : typeof value === 'string'
        ? 'string'
        : typeof value === 'number'
          ? 'number'
          : 'boolean';
  return <span className={`json-${kind}`}>{highlight(scalarText(value), needle)}</span>;
}

interface NodeProps {
  name: string | null;
  value: Json;
  depth: number;
  needle: string;
  openAll: boolean | null;
}

function Node({ name, value, depth, needle, openAll }: NodeProps) {
  const container = Array.isArray(value) || isObj(value);
  const [open, setOpen] = useState(openAll ?? depth < 2);
  const label =
    name === null ? null : (
      <>
        <span className="json-key">{highlight(name, needle)}</span>
        <span className="json-punct">: </span>
      </>
    );
  if (!container) {
    return (
      <li className="json-row">
        <span className="json-toggle-gap" aria-hidden="true" />
        {label}
        <Scalar value={value} needle={needle} />
      </li>
    );
  }
  const forced = needle !== '' && countMatches(value, needle) > 0;
  const shown = open || forced;
  const entries: [string, Json][] = Array.isArray(value)
    ? value.map((v, i) => [String(i), v])
    : Object.entries(value);
  const [l, r] = Array.isArray(value) ? ['[', ']'] : ['{', '}'];
  const n = size(value);
  return (
    <li className="json-row">
      <button
        type="button"
        className="json-toggle"
        aria-expanded={shown}
        aria-label={`${shown ? 'Collapse' : 'Expand'} ${name ?? 'root'}`}
        onClick={() => setOpen(!shown)}
      >
        {shown ? '\u25BE' : '\u25B8'}
      </button>
      {label}
      <span className="json-punct">{l}</span>
      {!shown && (
        <span className="json-summary">
          {' '}
          {n} {Array.isArray(value) ? (n === 1 ? 'item' : 'items') : n === 1 ? 'key' : 'keys'}{' '}
          <span className="json-punct">{r}</span>
        </span>
      )}
      {shown && (
        <>
          <ul className="json-children">
            {entries.map(([k, v]) => (
              <Node
                key={k}
                name={Array.isArray(value) ? null : k}
                value={v}
                depth={depth + 1}
                needle={needle}
                openAll={openAll}
              />
            ))}
          </ul>
          <span className="json-punct json-close">{r}</span>
        </>
      )}
    </li>
  );
}

interface Props {
  /** JSON text from the backend (already redacted). Parsed here and rendered as text only. */
  json: string;
  fileName: string;
}

/** Configuration item viewer: sections as tabs, a tree with expand and collapse per node and for
 * all, typed colours, search with highlighted matches, and a Raw tab. No HTML is injected. */
export function JsonViewer({ json, fileName }: Props) {
  const parsed = useMemo<Json | undefined>(() => {
    try {
      return JSON.parse(json) as Json;
    } catch {
      return undefined;
    }
  }, [json]);
  const pretty = useMemo(
    () => (parsed === undefined ? json : JSON.stringify(parsed, null, 2)),
    [parsed, json],
  );
  const sections = useMemo(() => {
    const m = new Map<SectionId, Json>();
    if (parsed !== undefined && isObj(parsed)) {
      const meta: { [k: string]: Json } = {};
      for (const [k, v] of Object.entries(parsed)) if (!SECTION_KEYS.includes(k)) meta[k] = v;
      m.set('metadata', meta);
      for (const s of SECTIONS) if ('key' in s) m.set(s.id, parsed[s.key] ?? null);
    }
    return m;
  }, [parsed]);
  const [tab, setTab] = useState<SectionId>(sections.size > 0 ? 'metadata' : 'raw');
  const [query, setQuery] = useState('');
  const [openAll, setOpenAll] = useState<{ value: boolean | null; rev: number }>({
    value: null,
    rev: 0,
  });
  const [copied, setCopied] = useState(false);
  const needle = query.trim().toLowerCase();
  const current = sections.get(tab);
  const matches =
    tab === 'raw'
      ? needle === ''
        ? 0
        : pretty.toLowerCase().split(needle).length - 1
      : current === undefined
        ? 0
        : countMatches(current, needle);
  const tabCount = (id: SectionId): number | null => {
    const v = sections.get(id);
    return v === undefined || id === 'metadata' ? null : size(v);
  };
  return (
    <div className="json-viewer">
      <div className="json-tools">
        <label>
          <span className="sr-only">Search in item</span>
          <input
            type="search"
            placeholder="Search keys and values"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
        <span className="json-matches" aria-live="polite">
          {needle === '' ? '' : `${matches} match${matches === 1 ? '' : 'es'}`}
        </span>
        <span className="json-tools-gap" />
        <button
          type="button"
          disabled={tab === 'raw'}
          onClick={() => setOpenAll((o) => ({ value: true, rev: o.rev + 1 }))}
        >
          Expand all
        </button>
        <button
          type="button"
          disabled={tab === 'raw'}
          onClick={() => setOpenAll((o) => ({ value: false, rev: o.rev + 1 }))}
        >
          Collapse all
        </button>
        <button
          type="button"
          onClick={() => {
            void copyText(pretty).then((ok) => setCopied(ok));
          }}
        >
          {copied ? 'Copied' : 'Copy JSON'}
        </button>
        <button type="button" onClick={() => downloadText(fileName, pretty, 'application/json')}>
          Download JSON
        </button>
      </div>
      <div role="tablist" aria-label="Item sections" className="tabstrip json-tabs">
        {SECTIONS.filter((s) => s.id === 'raw' || sections.has(s.id)).map((s) => {
          const n = tabCount(s.id);
          return (
            <button
              key={s.id}
              type="button"
              role="tab"
              id={`json-tab-${s.id}`}
              aria-selected={tab === s.id}
              aria-controls="json-panel"
              onClick={() => {
                setTab(s.id);
                setOpenAll((o) => ({ value: null, rev: o.rev + 1 }));
              }}
            >
              {s.label}
              {n !== null && <span className="badge">{n}</span>}
            </button>
          );
        })}
      </div>
      <div
        role="tabpanel"
        id="json-panel"
        aria-labelledby={`json-tab-${tab}`}
        className="json-panel"
        tabIndex={0}
      >
        {tab === 'raw' || current === undefined ? (
          <pre className="json-raw">{highlight(pretty, needle)}</pre>
        ) : size(current) === 0 ? (
          <p className="empty">Nothing in this section.</p>
        ) : (
          <ul className="json-tree" key={`${tab}-${openAll.rev}`}>
            <Node name={null} value={current} depth={0} needle={needle} openAll={openAll.value} />
          </ul>
        )}
      </div>
    </div>
  );
}
