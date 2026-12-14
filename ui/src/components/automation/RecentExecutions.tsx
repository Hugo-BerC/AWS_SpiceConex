import { useCallback, useEffect, useRef, useState } from 'react';
import { toAppError } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { AutomationExecutionDto } from '../../generated/AutomationExecutionDto';
import type { AutomationListRequest } from '../../generated/AutomationListRequest';
import type { ContextDto } from '../../generated/ContextDto';
import { StateChip } from '../StateChip';
import type { AutomationApi } from './Automation';
import { ErrorText } from './ErrorText';
import { chipState, FILTER_STATUSES, when } from './automationModel';

interface Props {
  context: ContextDto | null;
  api: Pick<AutomationApi, 'automationListExecutions'>;
  onOpen: (id: string) => void;
}

/** Recent executions in this account and Region (DescribeAutomationExecutions), with status,
 * runbook-prefix and problems-only filters. Child executions show their parent. */
export function RecentExecutions({ context, api, onOpen }: Props) {
  const [status, setStatus] = useState('');
  const [prefix, setPrefix] = useState('');
  const [problems, setProblems] = useState(false);
  const [items, setItems] = useState<AutomationExecutionDto[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [busy, setBusy] = useState(context !== null);
  const [error, setError] = useState<AppErrorDto | null>(null);
  const seq = useRef(0);

  // State is set in the callbacks only, so the first load can run from an effect.
  const fetchPage = useCallback(
    (req: AutomationListRequest) => {
      const mine = ++seq.current;
      api.automationListExecutions(req).then(
        (page) => {
          if (mine !== seq.current) return;
          setBusy(false);
          setError(null);
          setItems((old) => (req.next_token === null ? page.items : [...old, ...page.items]));
          setNext(page.next_token);
        },
        (e: unknown) => {
          if (mine !== seq.current) return;
          setBusy(false);
          setError(toAppError(e));
        },
      );
    },
    [api],
  );
  const load = (req: AutomationListRequest) => {
    setBusy(true);
    setError(null);
    fetchPage(req);
  };
  const request = (token: string | null): AutomationListRequest => ({
    status: status === '' ? null : status,
    document_prefix: prefix.trim() === '' ? null : prefix.trim(),
    problems_only: problems,
    next_token: token,
  });

  useEffect(() => {
    if (context !== null)
      fetchPage({ status: null, document_prefix: null, problems_only: false, next_token: null });
  }, [context, fetchPage]);

  if (context === null) return <p className="empty">Select a context first.</p>;
  return (
    <div className="auto-execs" aria-label="Recent executions">
      <form
        className="auto-exec-filters"
        onSubmit={(e) => {
          e.preventDefault();
          load(request(null));
        }}
      >
        <label>
          Status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">Any</option>
            {FILTER_STATUSES.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </label>
        <label>
          Runbook name starts with
          <input
            type="text"
            value={prefix}
            maxLength={128}
            onChange={(e) => setPrefix(e.target.value)}
          />
        </label>
        <label className="inline">
          <input
            type="checkbox"
            checked={problems}
            disabled={status !== ''}
            onChange={(e) => setProblems(e.target.checked)}
          />
          Problems only
        </label>
        <button type="submit" disabled={busy}>
          Apply
        </button>
      </form>
      <ErrorText error={error} />
      <table className="auto-exec-table">
        <caption className="note">{busy ? 'Loading…' : `${items.length} executions`}</caption>
        <thead>
          <tr>
            <th scope="col">Execution</th>
            <th scope="col">Runbook</th>
            <th scope="col">Status</th>
            <th scope="col">Started</th>
            <th scope="col">Ended</th>
          </tr>
        </thead>
        <tbody>
          {items.map((e) => (
            <tr key={e.execution_id}>
              <td>
                <button type="button" className="link mono" onClick={() => onOpen(e.execution_id)}>
                  {e.execution_id}
                </button>
                {e.parent_execution_id !== null && (
                  <span className="note">
                    {' '}
                    child of{' '}
                    <button
                      type="button"
                      className="link mono"
                      onClick={() => onOpen(e.parent_execution_id ?? '')}
                    >
                      {e.parent_execution_id.slice(0, 8)}
                    </button>
                  </span>
                )}
              </td>
              <td className="mono">{e.document_name}</td>
              <td>
                <StateChip state={chipState(e.chip)}>{e.status}</StateChip>
              </td>
              <td>{when(e.start)}</td>
              <td>{when(e.end)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {next !== null && (
        <button type="button" disabled={busy} onClick={() => load(request(next))}>
          Load more
        </button>
      )}
    </div>
  );
}
