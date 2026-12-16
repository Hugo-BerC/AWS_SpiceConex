import { useCallback, useEffect, useRef, useState } from 'react';
import { api, toAppError } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { ContextDto } from '../../generated/ContextDto';
import type { ExecModeDto } from '../../generated/ExecModeDto';
import type { FleetDto } from '../../generated/FleetDto';
import type { ConnectivityPlanRequest } from '../../generated/ConnectivityPlanRequest';
import type { AutomationDocSummaryDto } from '../../generated/AutomationDocSummaryDto';
import type { DocumentPlanRequest } from '../../generated/DocumentPlanRequest';
import type { HistoryDetailDto } from '../../generated/HistoryDetailDto';
import type { PatchPlanRequest } from '../../generated/PatchPlanRequest';
import type { PlanRequest } from '../../generated/PlanRequest';
import type { Action, ExecUi } from '../../state';
import { DeniedNotice } from '../DeniedNotice';
import { outdatedText, shortId } from './format';
import { ConnectivityForm } from './ConnectivityForm';
import { DocumentForm } from './DocumentForm';
import { initialDocForm } from './docModel';
import { History } from './History';
import { ModeBar } from './ModeBar';
import { Monitor } from './Monitor';
import { PatchForm } from './PatchForm';
import { PlanForm } from './PlanForm';
import { PlanReview } from './PlanReview';

interface Props {
  context: ContextDto | null;
  fleet: FleetDto | null;
  exec: ExecUi;
  dispatch: (a: Action) => void;
}

const EXPIRED: AppErrorDto = {
  kind: 'PlanExpired',
  user_message: 'The plan expired',
  detail_redacted: '',
  denied_action: null,
  recoverable: true,
};

/** The Commands area: execute mode, plan form, review, monitor and cancel (spec run-command,
 * requirement 10). It keeps no secret and no AWS request: the plan id is the only thing it sends
 * back to execute. Remote and AWS text is shown as text children only. */
export function Commands({ context, fleet, exec, dispatch }: Props) {
  const [mode, setMode] = useState<{ mode: ExecModeDto; at: number } | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [busy, setBusy] = useState(false);
  const [planError, setPlanError] = useState<AppErrorDto | null>(null);
  const [live, setLive] = useState('');
  const [tab, setTab] = useState<'run' | 'history'>('run');
  const [historySeen, setHistorySeen] = useState(false);
  const [openCommand, setOpenCommand] = useState<string | null>(null);
  const inflight = useRef(false);
  const refreshing = useRef(false);
  const focusForm = useRef(false);
  const root = useRef<HTMLDivElement>(null);
  const outdatedHeading = useRef<HTMLHeadingElement>(null);
  const announce = useCallback((text: string) => setLive(text), []);
  const production = context?.production === true;
  const readOnly = context?.read_only === true;

  const refreshMode = useCallback(() => {
    api.executeModeStatus().then(
      (m) => setMode({ mode: m, at: Date.now() }),
      () => setMode({ mode: { on: false, seconds_left: 0 }, at: Date.now() }),
    );
  }, []);
  useEffect(() => {
    refreshMode();
  }, [refreshMode]);

  // One clock for the mode countdown and the plan expiry. State changes are made in the callback.
  const watch = useRef({ mode, exec });
  useEffect(() => {
    watch.current = { mode, exec };
  });
  useEffect(() => {
    const id = setInterval(() => {
      const t = Date.now();
      setNow(t);
      const { mode: m, exec: e } = watch.current;
      if (m?.mode.on === true) {
        const left = Math.ceil(m.mode.seconds_left - (t - m.at) / 1000);
        if (left === 60 || left === 10) announce(`Execute mode ends in ${left} seconds`);
        if (left <= 0 && !refreshing.current) {
          refreshing.current = true;
          announce('Execute mode ended');
          api.executeModeStatus().then(
            (s) => {
              refreshing.current = false;
              setMode({ mode: s, at: Date.now() });
            },
            () => {
              refreshing.current = false;
              setMode({ mode: { on: false, seconds_left: 0 }, at: Date.now() });
            },
          );
        }
      }
      if (e.screen === 'review' && e.plan !== null && e.outdated === null) {
        const planLeft = e.plan.expires_in_seconds - (t - e.planAt) / 1000;
        if (planLeft <= 0) dispatch({ type: 'exec_outdated', error: EXPIRED });
      }
    }, 1000);
    return () => clearInterval(id);
  }, [announce, dispatch]);

  useEffect(() => {
    if (exec.outdated !== null) outdatedHeading.current?.focus();
  }, [exec.outdated]);
  useEffect(() => {
    if (exec.screen === 'form' && focusForm.current) {
      focusForm.current = false;
      root.current?.querySelector<HTMLElement>('button[type="submit"]')?.focus();
    }
  }, [exec.screen]);

  const modeLeft =
    mode?.mode.on === true
      ? Math.max(0, Math.ceil(mode.mode.seconds_left - Math.max(0, now - mode.at) / 1000))
      : 0;
  const modeOn = mode?.mode.on === true && modeLeft > 0;
  const planLeft =
    exec.plan === null
      ? 0
      : Math.max(
          0,
          Math.ceil(exec.plan.expires_in_seconds - Math.max(0, now - exec.planAt) / 1000),
        );

  const onPlan = (req: PlanRequest) => {
    if (inflight.current) return;
    inflight.current = true;
    setBusy(true);
    setPlanError(null);
    api.planCommand(req).then(
      (plan) => {
        inflight.current = false;
        setBusy(false);
        dispatch({ type: 'exec_planned', plan, at: Date.now() });
        announce('Plan ready. Review it before you execute.');
      },
      (e: unknown) => {
        inflight.current = false;
        setBusy(false);
        const err = toAppError(e);
        setPlanError(err);
        if (err.kind === 'ExecuteModeOff') refreshMode();
      },
    );
  };
  const onPlanPatch = (req: PatchPlanRequest) => {
    if (inflight.current) return;
    inflight.current = true;
    setBusy(true);
    setPlanError(null);
    api.planPatchBaseline(req).then(
      (plan) => {
        inflight.current = false;
        setBusy(false);
        dispatch({ type: 'exec_planned', plan, at: Date.now() });
        announce('Plan ready. Review it before you execute.');
      },
      (e: unknown) => {
        inflight.current = false;
        setBusy(false);
        const err = toAppError(e);
        setPlanError(err);
        if (err.kind === 'ExecuteModeOff') refreshMode();
      },
    );
  };
  const onPlanDocument = (req: DocumentPlanRequest) => {
    if (inflight.current) return;
    inflight.current = true;
    setBusy(true);
    setPlanError(null);
    api.planDocument(req).then(
      (plan) => {
        inflight.current = false;
        setBusy(false);
        dispatch({ type: 'exec_planned', plan, at: Date.now() });
        announce('Plan ready. Review it before you execute.');
      },
      (e: unknown) => {
        inflight.current = false;
        setBusy(false);
        const err = toAppError(e);
        setPlanError(err);
        if (err.kind === 'ExecuteModeOff') refreshMode();
      },
    );
  };
  const onPlanConnectivity = (req: ConnectivityPlanRequest) => {
    if (inflight.current) return;
    inflight.current = true;
    setBusy(true);
    setPlanError(null);
    api.planConnectivityCheck(req).then(
      (plan) => {
        inflight.current = false;
        setBusy(false);
        dispatch({ type: 'exec_planned', plan, at: Date.now() });
        announce('Plan ready. Review it before you execute.');
      },
      (e: unknown) => {
        inflight.current = false;
        setBusy(false);
        const err = toAppError(e);
        setPlanError(err);
        if (err.kind === 'ExecuteModeOff') refreshMode();
      },
    );
  };
  const onExecute = () => {
    const plan = exec.plan;
    if (plan === null || inflight.current) return;
    inflight.current = true;
    setBusy(true);
    api.executePlan(plan.plan_id).then(
      (run) => {
        inflight.current = false;
        setBusy(false);
        dispatch({ type: 'exec_started', run });
        announce(run.state === 'OutcomeUnknown' ? 'Send outcome unknown' : 'Command sent');
      },
      (e: unknown) => {
        inflight.current = false;
        setBusy(false);
        const err = toAppError(e);
        dispatch({ type: 'exec_outdated', error: err });
        if (err.kind === 'ExecuteModeOff') refreshMode();
      },
    );
  };
  const showHistory = (commandId: string | null) => {
    setHistorySeen(true);
    setOpenCommand(commandId);
    setTab('history');
  };
  // Run again: the same document, parameters and nodes go to the Run tab as a new plan form. The
  // plan is made, reviewed and executed there. Nothing is sent from the history.
  const runAgain = async (d: HistoryDetailDto) => {
    const name = d.row.document_name;
    const doc = await api.commandDescribeDocument(name, '$DEFAULT');
    const ref: AutomationDocSummaryDto = {
      name: doc.name,
      api_name: name,
      owner: doc.owner,
      version: doc.version,
      platform_types: doc.platform_types,
    };
    const given = new Map(d.parameters.map((p) => [p.name, p.value]));
    dispatch({ type: 'exec_choice', choice: 'document' });
    dispatch({
      type: 'exec_doc_form',
      docForm: {
        ...initialDocForm,
        ref,
        doc,
        version: '$DEFAULT',
        values: Object.fromEntries(doc.parameters.map((q) => [q.name, given.get(q.name) ?? ''])),
        selected: d.nodes.map((n) => n.node_id).slice(0, 50),
      },
    });
    dispatch({ type: 'exec_screen', screen: 'form' });
    setTab('run');
    announce('Plan form filled from the history. Review and plan it.');
  };
  const discard = () => {
    focusForm.current = true;
    dispatch({ type: 'exec_discard' });
  };

  const disabledReason =
    context === null
      ? 'Select a context first'
      : readOnly
        ? 'This context is read-only'
        : !modeOn
          ? 'Execute mode is off for this context. Turn it on to plan a command.'
          : null;

  return (
    <section className="commands" aria-label="Commands" ref={root}>
      <div className="screen-head">
        <h2>Commands</h2>
      </div>
      <div className="sr-only" role="status" aria-live="polite" aria-atomic="true">
        {live}
      </div>
      <div role="tablist" className="tabstrip" aria-label="Commands views">
        <button
          role="tab"
          type="button"
          aria-selected={tab === 'run'}
          onClick={() => setTab('run')}
        >
          Run
        </button>
        <button
          role="tab"
          type="button"
          aria-selected={tab === 'history'}
          onClick={() => showHistory(null)}
        >
          History
        </button>
      </div>
      {(tab === 'history' || historySeen) && (
        <div className="commands-tab" hidden={tab !== 'history'}>
          <History
            context={context}
            fleet={fleet}
            api={api}
            openCommandId={openCommand}
            onOpened={() => setOpenCommand(null)}
            onRunAgain={runAgain}
          />
        </div>
      )}
      <div className="commands-tab" hidden={tab !== 'run'}>
        <ModeBar
          mode={mode?.mode ?? null}
          left={modeLeft}
          production={production}
          readOnly={readOnly}
          hasContext={context !== null}
          onMode={(m) => {
            setMode({ mode: m, at: Date.now() });
            announce(m.on ? 'Execute mode is on' : 'Execute mode is off');
          }}
        />
        {exec.outdated !== null ? (
          <section className="outdated" aria-labelledby="h-outdated">
            <h3 id="h-outdated" tabIndex={-1} ref={outdatedHeading}>
              The plan can no longer be executed
            </h3>
            <p role="alert">{outdatedText(exec.outdated)}</p>
            {exec.outdated.denied_action !== null && <DeniedNotice error={exec.outdated} />}
            {exec.outdated.kind === 'TargetsChanged' && exec.outdated.detail_redacted !== '' && (
              <pre>{exec.outdated.detail_redacted}</pre>
            )}
            <button type="button" className="primary" onClick={discard}>
              Create a new plan
            </button>
          </section>
        ) : exec.screen === 'review' && exec.plan !== null ? (
          <PlanReview
            plan={exec.plan}
            fleet={fleet}
            left={planLeft}
            busy={busy}
            readOnly={readOnly}
            onExecute={onExecute}
            onDiscard={discard}
          />
        ) : exec.screen === 'monitor' && exec.run !== null ? (
          <>
            {exec.run.command_id !== null && (
              <p className="run-notice">
                <button
                  type="button"
                  className="link"
                  onClick={() => showHistory(exec.run?.command_id ?? null)}
                >
                  Open this command in History
                </button>
              </p>
            )}
            <Monitor
              run={exec.run}
              production={production}
              readOnly={readOnly}
              monitoring={exec.monitoring}
              presetRows={exec.presetRows}
              onRun={(run) => dispatch({ type: 'exec_run', run })}
              onMonitoring={(on) => {
                dispatch({ type: 'exec_monitoring', on });
                announce(
                  on
                    ? 'Monitoring resumed'
                    : 'Monitoring stopped. The command may still be running.',
                );
              }}
              onBack={() => {
                dispatch({ type: 'exec_monitoring', on: false });
                dispatch({ type: 'exec_screen', screen: 'form' });
              }}
              onClear={() => {
                focusForm.current = true;
                dispatch({ type: 'exec_clear_run' });
              }}
              announce={announce}
            />
          </>
        ) : (
          <>
            {exec.run !== null && (
              <p role="note" className="run-notice">
                Run {shortId(exec.run.run_id)} is not monitored. The command may still be running on
                AWS.{' '}
                <button
                  type="button"
                  className="link"
                  onClick={() => dispatch({ type: 'exec_screen', screen: 'monitor' })}
                >
                  Open run {shortId(exec.run.run_id)}
                </button>
              </p>
            )}
            <fieldset className="preset-choice">
              <legend>What to run</legend>
              <label className="inline">
                <input
                  type="radio"
                  name="preset"
                  checked={exec.choice === 'custom'}
                  onChange={() => {
                    setPlanError(null);
                    dispatch({ type: 'exec_choice', choice: 'custom' });
                  }}
                />
                Custom command
              </label>
              <label className="inline">
                <input
                  type="radio"
                  name="preset"
                  checked={exec.choice === 'connectivity'}
                  onChange={() => {
                    setPlanError(null);
                    dispatch({ type: 'exec_choice', choice: 'connectivity' });
                  }}
                />
                Connectivity check
              </label>
              <label className="inline">
                <input
                  type="radio"
                  name="preset"
                  checked={exec.choice === 'patch'}
                  onChange={() => {
                    setPlanError(null);
                    dispatch({ type: 'exec_choice', choice: 'patch' });
                  }}
                />
                Patch baseline
              </label>
              <label className="inline">
                <input
                  type="radio"
                  name="preset"
                  checked={exec.choice === 'document'}
                  onChange={() => {
                    setPlanError(null);
                    dispatch({ type: 'exec_choice', choice: 'document' });
                  }}
                />
                Any SSM document
              </label>
            </fieldset>
            {exec.choice === 'document' ? (
              <DocumentForm
                context={context}
                api={api}
                values={exec.docForm}
                onChange={(docForm) => dispatch({ type: 'exec_doc_form', docForm })}
                fleet={context === null ? null : fleet}
                production={production}
                disabledReason={disabledReason}
                busy={busy}
                error={planError}
                onPlan={onPlanDocument}
              />
            ) : exec.choice === 'patch' ? (
              <PatchForm
                values={exec.patch}
                onChange={(patch) => dispatch({ type: 'exec_patch_form', patch })}
                fleet={context === null ? null : fleet}
                production={production}
                disabledReason={disabledReason}
                busy={busy}
                error={planError}
                onPlan={onPlanPatch}
              />
            ) : exec.choice === 'connectivity' ? (
              <ConnectivityForm
                values={exec.conn}
                onChange={(conn) => dispatch({ type: 'exec_conn_form', conn })}
                fleet={context === null ? null : fleet}
                production={production}
                disabledReason={disabledReason}
                busy={busy}
                error={planError}
                onPlan={onPlanConnectivity}
              />
            ) : (
              <PlanForm
                values={exec.form}
                onChange={(form) => dispatch({ type: 'exec_form', form })}
                fleet={context === null ? null : fleet}
                production={production}
                disabledReason={disabledReason}
                busy={busy}
                error={planError}
                onPlan={onPlan}
              />
            )}
          </>
        )}
      </div>
    </section>
  );
}
