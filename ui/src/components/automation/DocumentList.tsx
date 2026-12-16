import { useCallback, useEffect, useRef, useState } from 'react';
import { toAppError } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { AutomationDocSummaryDto } from '../../generated/AutomationDocSummaryDto';
import type { ContextDto } from '../../generated/ContextDto';
import type { AutomationApi } from './Automation';
import { ErrorText } from './ErrorText';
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
}

/** Automation documents of one owner. "Search" asks AWS (pages are read until there are matches),
 * the filter box narrows the loaded list as you type. */
export function DocumentList({
  context,
  api,
  selected,
  onSelect,
  onOpenPatchInCommands,
  kind = 'runbook',
  initialOwner = 'self',
}: Props) {
  const noun = kind === 'document' ? 'documents' : 'runbooks';
  const [owner, setOwner] = useState<Owner>(initialOwner);
  const [search, setSearch] = useState('');
  const [filter, setFilter] = useState('');
  const [docs, setDocs] = useState<AutomationDocSummaryDto[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [busy, setBusy] = useState(context !== null);
  const [error, setError] = useState<AppErrorDto | null>(null);
  const seq = useRef(0);

  // State is set in the callbacks only, so the first load can run from an effect.
  const fetchPage = useCallback(
    (o: Owner, s: string, token: string | null) => {
      const mine = ++seq.current;
      api.automationListDocuments(o, s, token).then(
        (page) => {
          if (mine !== seq.current) return;
          setBusy(false);
          setError(null);
          setDocs((old) => (token === null ? page.items : [...old, ...page.items]));
          setNext(page.next_token);
        },
        (e: unknown) => {
          if (mine !== seq.current) return;
          setBusy(false);
          if (token === null) setDocs([]);
          setNext(null);
          setError(toAppError(e));
        },
      );
    },
    [api],
  );
  const load = (o: Owner, s: string, token: string | null) => {
    setBusy(true);
    setError(null);
    fetchPage(o, s, token);
  };

  useEffect(() => {
    if (context !== null) fetchPage(initialOwner, '', null);
  }, [context, fetchPage, initialOwner]);

  const shown = filterDocs(docs, filter);
  return (
    <div className="auto-docs" aria-label={kind === 'document' ? 'Documents' : 'Runbooks'}>
      <div className="auto-doc-controls">
        <label>
          Owner
          <select
            value={owner}
            disabled={context === null}
            onChange={(e) => {
              const o = e.target.value as Owner;
              setOwner(o);
              load(o, search, null);
            }}
          >
            {OWNERS.map((o) => (
              <option key={o.id} value={o.id}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        <form
          className="auto-search"
          onSubmit={(e) => {
            e.preventDefault();
            load(owner, search, null);
          }}
        >
          <label>
            Search by name (AWS)
            <input
              type="search"
              value={search}
              maxLength={128}
              disabled={context === null}
              onChange={(e) => setSearch(e.target.value)}
            />
          </label>
          <button type="submit" disabled={context === null || busy}>
            Search
          </button>
        </form>
        <label>
          Filter loaded list
          <input
            type="text"
            value={filter}
            placeholder="Type to filter"
            onChange={(e) => setFilter(e.target.value)}
          />
        </label>
      </div>
      {kind === 'runbook' && (mentionsPatch(search) || mentionsPatch(filter)) && (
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
      <ErrorText error={error} />
      {context === null ? (
        <p className="empty">Select a context first.</p>
      ) : (
        <>
          <p className="note">
            {busy
              ? 'Loading…'
              : `${docs.length} ${noun} loaded${next !== null ? ' (more available)' : ''}, ${shown.length} shown`}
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
          {next !== null && (
            <button type="button" disabled={busy} onClick={() => load(owner, search, next)}>
              Load more
            </button>
          )}
        </>
      )}
    </div>
  );
}
