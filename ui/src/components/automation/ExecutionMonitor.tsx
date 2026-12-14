import { useEffect, useRef, useState } from 'react';
import { toAppError } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { AutomationExecutionDto } from '../../generated/AutomationExecutionDto';
import type { NameValueDto } from '../../generated/NameValueDto';
import { StateChip } from '../StateChip';
import type { AutomationApi } from './Automation';
import { ErrorText } from './ErrorText';
import { chipState, when } from './automationModel';

interface Props {
  execution: AutomationExecutionDto | null;
  production: boolean;
  readOnly: boolean;
  notice: string | null;
  error: AppErrorDto | null;
  api: Pick<AutomationApi, 'automationPoll' | 'automationStop'>;
  onExecution: (e: AutomationExecutionDto) => void;
  onOpen: (id: string) => void;
  onBack: () => void;
  announce: (text: string) => void;
}

function Outputs({ items, label }: { items: NameValueDto[]; label: string }) {
  if (items.length === 0) return null;
  return (
    <dl className="auto-outputs" aria-label={label}>
      {items.map((o) => (
        <div key={o.name}>
          <dt>
            <code>{o.name}</code>
          </dt>
          <dd>
            <pre className="output-box">{o.value}</pre>
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** One execution: status verbatim with a chip, the step timeline and the outputs, polled on the
 * backend's schedule (3 s growing to 15 s). Stopping the monitor stops the polling only: the
 * execution may still be running. Cancel is a request to AWS with no guarantee. */
export function ExecutionMonitor(p: Props) {
  const { execution, api, onExecution, announce } = p;
  const [monitoring, setMonitoring] = useState(true);
  const [pollError, setPollError] = useState<AppErrorDto | null>(null);
  const [stopError, setStopError] = useState<AppErrorDto | null>(null);
  const [stopping, setStopping] = useState(false);
  const lastStatus = useRef('');

  const id = execution?.execution_id ?? null;
  const terminal = execution?.terminal === true;
  const delay = Math.max(3, execution?.next_poll_seconds ?? 3) * 1000;
  useEffect(() => {
    if (id === null || terminal || !monitoring) return;
    const t = setTimeout(() => {
      api.automationPoll(id).then(
        (e) => {
          setPollError(null);
          onExecution(e);
        },
        (e: unknown) => setPollError(toAppError(e)),
      );
    }, delay);
    return () => clearTimeout(t);
  }, [id, terminal, monitoring, delay, execution, api, onExecution]);
  useEffect(() => {
    if (execution !== null && execution.status !== lastStatus.current) {
      lastStatus.current = execution.status;
      if (execution.status !== '') announce(`Execution status ${execution.status}`);
    }
  }, [execution, announce]);

  const stop = () => {
    if (id === null) return;
    setStopping(true);
    setStopError(null);
    api.automationStop(id).then(
      (e) => {
        setStopping(false);
        onExecution(e);
        announce('Cancel requested');
      },
      (e: unknown) => {
        setStopping(false);
        setStopError(toAppError(e));
      },
    );
  };

  return (
    <section
      className={p.production ? 'monitor production' : 'monitor'}
      aria-labelledby="h-auto-monitor"
    >
      <h3 id="h-auto-monitor">
        Execution <code>{id ?? '…'}</code>
        {p.production && <span className="prod-tag">PRODUCTION</span>}
      </h3>
      {p.notice !== null && (
        <p role="note" className="warnbox">
          {p.notice}
        </p>
      )}
      <ErrorText error={p.error} />
      {execution === null ? (
        p.error === null && <p className="note">Reading the execution…</p>
      ) : (
        <>
          <p className="auto-status">
            <StateChip state={chipState(execution.chip)}>
              {execution.status === '' ? 'not read yet' : execution.status}
            </StateChip>{' '}
            {execution.cancel_requested && <strong>Cancel requested. </strong>}
            <span className="note">
              {execution.terminal
                ? 'Final status reported by AWS.'
                : monitoring
                  ? `Next read in ${execution.next_poll_seconds} s.`
                  : 'Monitoring stopped. The execution may still be running on AWS.'}{' '}
              {execution.calls} read calls.
            </span>
          </p>
          <ul className="plan-limits">
            <li>
              Runbook <code>{execution.document_name}</code>
              {execution.document_version !== '' && <>, version {execution.document_version}</>}
            </li>
            {execution.parent_execution_id !== null && (
              <li>
                Child of execution{' '}
                <button
                  type="button"
                  className="link"
                  onClick={() => p.onOpen(execution.parent_execution_id ?? '')}
                >
                  {execution.parent_execution_id}
                </button>
              </li>
            )}
            {execution.start !== null && <li>Started {when(execution.start)}</li>}
            {execution.end !== null && <li>Ended {when(execution.end)}</li>}
            {execution.executed_by !== null && (
              <li>
                Executed by <code>{execution.executed_by}</code>
              </li>
            )}
            {execution.current_step !== null && !execution.terminal && (
              <li>
                Current step {execution.current_step}
                {execution.current_action !== null && <> ({execution.current_action})</>}
              </li>
            )}
          </ul>
          {execution.failure_message !== null && (
            <div className="error" role="alert">
              <strong>Failure message</strong>
              <pre className="output-box">{execution.failure_message}</pre>
            </div>
          )}
          {execution.denied_action !== null && (
            <p role="alert" className="error">
              Denied action: <code>{execution.denied_action.action}</code>
            </p>
          )}
          {execution.notice !== null && <p role="note">{execution.notice}</p>}
          <ErrorText error={pollError} />
          <h4>Steps ({execution.steps.length})</h4>
          {execution.steps_error !== null && (
            <p role="alert" className="error">
              Steps could not be read: {execution.steps_error}
            </p>
          )}
          {execution.steps.length === 0 && execution.steps_error === null ? (
            <p className="empty">No steps reported yet.</p>
          ) : (
            <ol className="auto-steps">
              {execution.steps.map((s, i) => (
                <li key={`${i}-${s.name}`}>
                  <p>
                    <strong>{s.name}</strong> <span className="mono">{s.action}</span>{' '}
                    <StateChip state={chipState(s.chip)}>{s.status}</StateChip>
                  </p>
                  {(s.start !== null || s.end !== null) && (
                    <p className="note">
                      {s.start !== null && <>Started {when(s.start)}. </>}
                      {s.end !== null && <>Ended {when(s.end)}.</>}
                    </p>
                  )}
                  {s.failure_message !== null && (
                    <pre className="output-box" aria-label={`Failure of ${s.name}`}>
                      {s.failure_message}
                    </pre>
                  )}
                  <Outputs items={s.outputs} label={`Outputs of ${s.name}`} />
                </li>
              ))}
            </ol>
          )}
          {execution.outputs.length > 0 && (
            <>
              <h4>Execution outputs</h4>
              <Outputs items={execution.outputs} label="Execution outputs" />
            </>
          )}
          <p className="cancel-text">{execution.cancel_text}</p>
          <ErrorText error={stopError} />
        </>
      )}
      <div className="form-actions between">
        <button type="button" onClick={p.onBack}>
          Back
        </button>
        <span className="actions">
          {!terminal && execution !== null && (
            <button
              type="button"
              onClick={() => {
                setMonitoring(!monitoring);
                announce(
                  monitoring
                    ? 'Monitoring stopped. The execution may still be running.'
                    : 'Monitoring resumed',
                );
              }}
            >
              {monitoring ? 'Stop monitoring' : 'Resume monitoring'}
            </button>
          )}
          {!terminal && execution !== null && (
            <button
              type="button"
              className="danger"
              disabled={p.readOnly || stopping || execution.cancel_requested}
              onClick={stop}
            >
              {execution.cancel_requested ? 'Cancel requested' : 'Cancel execution'}
            </button>
          )}
        </span>
      </div>
    </section>
  );
}
