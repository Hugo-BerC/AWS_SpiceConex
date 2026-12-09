import { useEffect, useRef, useState } from 'react';
import { api, toAppError } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { CommandRunDto } from '../../generated/CommandRunDto';
import type { ConnectivityRowDto } from '../../generated/ConnectivityRowDto';
import type { OutputDto } from '../../generated/OutputDto';
import { DeniedNotice } from '../DeniedNotice';
import { StateChip } from '../StateChip';
import { chipKind, shortId } from './format';
import { ConnectivityResults } from './ConnectivityResults';
import { OutputPanel } from './OutputPanel';

interface Props {
  run: CommandRunDto;
  production: boolean;
  readOnly: boolean;
  monitoring: boolean;
  /** Decoded rows of a connectivity run, for the results table. */
  presetRows: ConnectivityRowDto[] | null;
  onRun: (r: CommandRunDto) => void;
  onMonitoring: (on: boolean) => void;
  onBack: () => void;
  onClear: () => void;
  announce: (text: string) => void;
}

/** States in which AWS may still be working and the app polls. */
export const POLLING_STATES = ['Sent', 'Monitoring', 'CancelRequested'];

/** What changed between two views of a run, in words for the live region. */
export function describeChange(prev: CommandRunDto, next: CommandRunDto): string | null {
  const parts: string[] = [];
  for (const n of next.nodes) {
    const before = prev.nodes.find((x) => x.id === n.id);
    if (n.terminal && before?.terminal !== true) {
      parts.push(`${n.name ?? n.id} finished: ${n.status}`);
    }
  }
  if (next.state === 'Finished' && prev.state !== 'Finished') {
    parts.push(`Run finished: ${next.command_status}`);
  }
  return parts.length === 0 ? null : parts.join('. ');
}

function Notice({ run }: { run: CommandRunDto }) {
  return (
    <>
      {run.denied_action !== null && (
        <div className="error" role="alert">
          <DeniedNotice
            error={{
              kind: 'AccessDenied',
              user_message: 'Access denied',
              detail_redacted: '',
              denied_action: run.denied_action,
              recoverable: true,
            }}
          />
        </div>
      )}
      {run.notice !== null && <p role="note">{run.notice}</p>}
    </>
  );
}

/** Monitor and cancel (design sections 4, 6 and 7). AWS strings are shown verbatim next to the
 * app's own chip. Polling follows the schedule the backend returns, never faster. */
export function Monitor(p: Props) {
  const { run } = p;
  const heading = useRef<HTMLHeadingElement>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [output, setOutput] = useState<OutputDto | null>(null);
  const [error, setError] = useState<AppErrorDto | null>(null);
  const [cancelError, setCancelError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [retry, setRetry] = useState(0);
  const polling = p.monitoring && POLLING_STATES.includes(run.state);
  const latest = useRef(run);
  useEffect(() => {
    latest.current = run;
  });
  useEffect(() => {
    heading.current?.focus();
  }, []);
  useEffect(() => {
    if (!polling) return;
    const wait = Math.max(1, run.next_poll_seconds) * 1000;
    const id = setTimeout(() => {
      const before = latest.current;
      api.pollCommand(before.run_id).then(
        (next) => {
          const said = describeChange(before, next);
          if (said !== null) p.announce(said);
          p.onRun(next);
        },
        (e: unknown) => {
          setError(toAppError(e));
          setRetry((n) => n + 1);
        },
      );
    }, wait);
    return () => clearTimeout(id);
    // `p` changes every render. The schedule depends on the run, the polling flag and retries.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [polling, run, retry]);

  const canCancel = (run.state === 'Sent' || run.state === 'Monitoring') && !p.readOnly && !busy;
  const cancel = (ids: string[] | null) => {
    setBusy(true);
    setCancelError(null);
    api.cancelCommand(run.run_id, ids).then(
      (next) => {
        setBusy(false);
        p.announce('Cancel requested. Waiting for AWS to report a final state.');
        p.onRun(next);
      },
      () => {
        setBusy(false);
        setCancelError('Cancel not confirmed. The state is unchanged and monitoring continues.');
      },
    );
  };
  const openOutput = (nodeId: string) => {
    setError(null);
    api.getInvocationOutput(run.run_id, nodeId).then(setOutput, (e: unknown) => {
      setError(toAppError(e));
    });
  };
  const find = () => {
    setBusy(true);
    setError(null);
    api.findCommand(run.run_id).then(
      (next) => {
        setBusy(false);
        p.onRun(next);
        p.announce(next.command_id !== null ? 'Command found' : 'Command not found');
      },
      (e: unknown) => {
        setBusy(false);
        setError(toAppError(e));
      },
    );
  };
  const toggle = (id: string, on: boolean) =>
    setSelected((s) => (on ? [...s, id] : s.filter((x) => x !== id)));
  const stopped =
    run.state === 'MonitoringStopped' || (!p.monitoring && POLLING_STATES.includes(run.state));
  const outputName =
    output === null ? null : (run.nodes.find((n) => n.id === output.node_id)?.name ?? null);
  return (
    <section className={p.production ? 'monitor production' : 'monitor'} aria-labelledby="h-run">
      <h3 id="h-run" tabIndex={-1} ref={heading}>
        Run {shortId(run.run_id)}
        {p.production && <span className="prod-tag">PRODUCTION</span>}
      </h3>
      <p>
        Command <code>{run.command_id ?? 'not sent yet'}</code> Status{' '}
        <strong>{run.command_status === '' ? run.state : run.command_status}</strong>
        {run.command_status_details !== '' && run.command_status_details !== run.command_status
          ? ` (${run.command_status_details})`
          : ''}
        . Calls made: {run.calls}.
        {polling && <> Next refresh in {Math.max(1, run.next_poll_seconds)} s.</>}
      </p>
      <p>
        Targets {run.target_count}, completed {run.completed_count}, errors {run.error_count},
        delivery timed out {run.delivery_timed_out_count}.
      </p>
      {run.state === 'CancelRequested' && (
        <div className="warnbox" role="note">
          <StateChip state="unknown">CANCEL REQUESTED</StateChip> Waiting for AWS to report a final
          state. The command is still shown as running until AWS reports otherwise.
        </div>
      )}
      <p className="cancel-text">{run.cancel_text}</p>
      {run.state === 'OutcomeUnknown' && (
        <div className="warnbox" role="note">
          Send outcome unknown. The command may or may not have started. SpiceConex did not retry.
          There is no resend: a new plan is required.
        </div>
      )}
      {run.state === 'Finished' && (
        <p role="status">
          <strong>Finished: {run.command_status}</strong>
        </p>
      )}
      {run.state === 'MonitorError' && (
        <p role="note">Monitoring stopped because AWS reported an error for this command.</p>
      )}
      {stopped && <p role="note">Monitoring stopped. The command may still be running on AWS.</p>}
      <Notice run={run} />
      {error !== null && (
        <div className="error" role="alert">
          {error.denied_action !== null ? (
            <DeniedNotice error={error} />
          ) : (
            <strong>{error.user_message}</strong>
          )}
        </div>
      )}
      {cancelError !== null && (
        <p className="error" role="alert">
          {cancelError}
        </p>
      )}
      {run.nodes.length > 0 && (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Pick</th>
                <th scope="col">Node</th>
                <th scope="col">ID</th>
                <th scope="col">State</th>
                <th scope="col">Status (as AWS returns it)</th>
                <th scope="col">Details</th>
                <th scope="col">Output</th>
              </tr>
            </thead>
            <tbody>
              {run.nodes.map((n) => (
                <tr key={n.id}>
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Cancel ${n.id}`}
                      checked={selected.includes(n.id)}
                      disabled={n.terminal || !canCancel}
                      onChange={(e) => toggle(n.id, e.target.checked)}
                    />
                  </td>
                  <td>{n.name ?? ''}</td>
                  <td className="id">{n.id}</td>
                  <td>
                    <StateChip state={chipKind(n.chip)}>{n.chip}</StateChip>
                  </td>
                  <td>{n.not_visible_yet ? 'not visible yet' : n.status}</td>
                  <td>{n.status_details}</td>
                  <td>
                    <button
                      type="button"
                      aria-label={`Open output of ${n.id}`}
                      disabled={n.not_visible_yet || n.status === 'Pending'}
                      onClick={() => openOutput(n.id)}
                    >
                      Open output
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {run.preset !== null && (
        <ConnectivityResults run={run} rows={p.presetRows} announce={p.announce} />
      )}
      <div className="form-actions between">
        <span className="actions">
          <button type="button" disabled={!canCancel} onClick={() => cancel(null)}>
            Cancel command
          </button>
          <button
            type="button"
            disabled={!canCancel || selected.length === 0}
            onClick={() => cancel(selected)}
          >
            Cancel selected nodes
          </button>
          {p.readOnly && <span role="note">This context is read-only</span>}
        </span>
        <span className="actions">
          {run.find_available && (
            <button type="button" disabled={busy} onClick={find}>
              Search for command
            </button>
          )}
          {polling && (
            <button type="button" onClick={() => p.onMonitoring(false)}>
              Stop monitoring
            </button>
          )}
          {stopped && run.state !== 'MonitorError' && (
            <button type="button" onClick={() => p.onMonitoring(true)}>
              Resume monitoring
            </button>
          )}
          {(run.state === 'Finished' || run.find_available || run.state === 'MonitorError') && (
            <button type="button" onClick={p.onClear}>
              Discard run
            </button>
          )}
          <button type="button" onClick={p.onBack}>
            Back
          </button>
        </span>
      </div>
      {output !== null && (
        <OutputPanel output={output} name={outputName} onClose={() => setOutput(null)} />
      )}
    </section>
  );
}
