import { useCallback, useEffect, useRef, useState } from 'react';
import { toAppError } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { AutomationDocSummaryDto } from '../../generated/AutomationDocSummaryDto';
import type { ContextDto } from '../../generated/ContextDto';
import type { AutomationApi } from './Automation';
import { ErrorText } from './ErrorText';
import { documentCache, type DocEntry } from './documentCache';
import { filterDocs, mentionsPatch, OWNERS, type Owner } from './automationModel';

interface Props {
  context: ContextDto | null;
  api: Pick<AutomationApi, 'automationListDocuments'>;
  selected: string | null;
  onSelect: (d: AutomationDocSummaryDto) => void;
  /** Opens Commands with the patch baseline form. */
  onOpenPatchInCommands?: () => void;
  /** `document` lists Run Command documents (Commands, "Any SSM document"), `runbook` lists
   * Automation runbooks. */
  kind?: 'runbook' | 'document';
  /** The owner shown first. */
  initialOwner?: Owner;
  /** Pause between two pages, so a long list never bursts into AWS's `ListDocuments` limit. */
  pageDelayMs?: number;
}

/** At most this many rows are drawn. The filter works on the whole loaded list. */
export const RENDER_CAP = 200;
const FILTER_DEBOUNCE_MS = 200;

type Entry = DocEntry;
interface LoadState extends Entry {
  loading: boolean;
  error: AppErrorDto | null;
}

const cache = documentCache;

const empty: LoadState = { docs: [], next: null, complete: false, loading: false, error: null };
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** Documents of one owner. The list is read with `ListDocuments` only (no per-document describe),
 * one page after the other with a progress count, cached, and searched in memory. A throttled
 * page stops the load with a message and a Retry that continues from the same page. */
export function DocumentList({
  context,
  api,
  selected,
  onSelect,
  onOpenPatchInCommands,
  kind = 'runbook',
  initialOwner = 'self',
  pageDelayMs = 150,
}: Props) {
  const noun = kind === 'document' ? 'documents' : 'runbooks';
  const [owner, setOwner] = useState<Owner>(initialOwner);
  const [text, setText] = useState('');
  const [filter, setFilter] = useState('');
  const [state, setState] = useState<LoadState>(empty);
  // The parent may build a new `api` object on every render. Reading it through a ref keeps one
  // load per (context, owner) instead of one per render.
  const apiRef = useRef(api);
  useEffect(() => {
    apiRef.current = api;
  });
  const run = useRef(0);
  const key =
    context === null
      ? null
      : `${kind}|${context.profile}|${context.account_id}|${context.region}|${context.generation}|${owner}`;

  const load = useCallback(
    async (k: string, o: Owner, from: Entry | undefined) => {
      const mine = ++run.current;
      let entry: Entry = from ?? { docs: [], next: null, complete: false };
      await Promise.resolve();
      if (mine !== run.current) return;
      setState({ ...entry, loading: true, error: null });
      while (!entry.complete) {
        let page;
        try {
          page = await apiRef.current.automationListDocuments(o, '', entry.next);
        } catch (e: unknown) {
          if (mine === run.current) {
            cache.set(k, entry);
            setState({ ...entry, loading: false, error: toAppError(e) });
          }
          return;
        }
        if (mine !== run.current) return;
        entry = {
          docs: [...entry.docs, ...page.items],
          next: page.next_token,
          complete: page.next_token === null,
        };
        cache.set(k, entry);
        setState({ ...entry, loading: !entry.complete, error: null });
        if (!entry.complete && pageDelayMs > 0) {
          await sleep(pageDelayMs);
          if (mine !== run.current) return;
        }
      }
    },
    [pageDelayMs],
  );

  useEffect(() => {
    if (key === null) return;
    const hit = cache.get(key);
    if (hit?.complete === true) {
      // Cached: no call. The state is set from a microtask, not in the effect body.
      const mine = ++run.current;
      void Promise.resolve().then(() => {
        if (mine === run.current) setState({ ...hit, loading: false, error: null });
      });
    } else {
      void load(key, owner, hit);
    }
    return () => {
      run.current += 1;
    };
  }, [key, owner, load]);

  useEffect(() => {
    const id = setTimeout(() => setFilter(text), FILTER_DEBOUNCE_MS);
    return () => clearTimeout(id);
  }, [text]);

  const matches = filterDocs(state.docs, filter);
  const shown = matches.slice(0, RENDER_CAP);
  const throttled = state.error?.kind === 'Throttled';
  const retry = () => {
    if (key !== null) void load(key, owner, cache.get(key));
  };
  const reload = () => {
    if (key === null) return;
    cache.delete(key);
    void load(key, owner, undefined);
  };
  return (
    <div className="auto-docs" aria-label={kind === 'document' ? 'Documents' : 'Runbooks'}>
      <div className="auto-doc-controls">
        <label>
          Owner
          <select
            value={owner}
            disabled={context === null}
            onChange={(e) => setOwner(e.target.value as Owner)}
          >
            {OWNERS.map((o) => (
              <option key={o.id} value={o.id}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Search {noun}
          <input
            type="search"
            value={text}
            maxLength={128}
            placeholder="Type to filter the loaded list"
            disabled={context === null}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <button type="button" disabled={context === null || state.loading} onClick={reload}>
          Reload list
        </button>
      </div>
      {kind === 'runbook' && (mentionsPatch(text) || mentionsPatch(filter)) && (
        <div role="note" className="warnbox patch-hint">
          <strong>AWS-RunPatchBaseline is a Run Command document</strong>, not an Automation
          runbook: open it in Commands. Automation patch runbooks such as
          AWS-PatchInstanceWithRollback and AWS-PatchAsgInstance are listed under Amazon.{' '}
          {onOpenPatchInCommands !== undefined && (
            <button type="button" onClick={onOpenPatchInCommands}>
              Open AWS-RunPatchBaseline in Commands
            </button>
          )}
        </div>
      )}
      {throttled ? (
        <div role="alert" className="warnbox throttled-note">
          <strong>AWS is limiting how fast the list can be read (request throttled).</strong>{' '}
          {state.docs.length} {noun} are loaded and usable. The rest loads when you retry.{' '}
          <button type="button" onClick={retry}>
            Retry
          </button>
        </div>
      ) : (
        state.error !== null && (
          <>
            <ErrorText error={state.error} />
            <button type="button" onClick={retry}>
              Retry
            </button>
          </>
        )
      )}
      {context === null ? (
        <p className="empty">Select a context first.</p>
      ) : (
        <>
          <p className="note" role="status">
            {state.loading
              ? `Loading… ${state.docs.length} ${noun} so far`
              : `${state.docs.length} ${noun} loaded${state.next !== null ? ' (more available)' : ''}, ${matches.length} match`}
            {matches.length > shown.length && `, first ${shown.length} shown`}
          </p>
          <ul className="auto-doc-list">
            {shown.map((d) => (
              <li key={`${d.owner}/${d.name}`}>
                <button
                  type="button"
                  aria-pressed={selected === d.api_name}
                  onClick={() => onSelect(d)}
                >
                  <span className="mono">{d.name}</span>
                  <span className="note">
                    {' '}
                    {d.owner}, v{d.version}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
