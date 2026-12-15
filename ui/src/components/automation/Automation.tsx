import { useCallback, useEffect, useRef, useState } from 'react';
import { toAppError, type api as realApi } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { AutomationDocDto } from '../../generated/AutomationDocDto';
import type { AutomationDocSummaryDto } from '../../generated/AutomationDocSummaryDto';
import type { AutomationExecutionDto } from '../../generated/AutomationExecutionDto';
import type { AutomationPlanDto } from '../../generated/AutomationPlanDto';
import type { ContextDto } from '../../generated/ContextDto';
import type { ExecModeDto } from '../../generated/ExecModeDto';
import type { FleetDto } from '../../generated/FleetDto';
import { outdatedText } from '../commands/format';
import { ModeBar } from '../commands/ModeBar';
import { AutomationReview } from './AutomationReview';
import { DocumentList } from './DocumentList';
import { ExecutionMonitor } from './ExecutionMonitor';
import { ParamForm } from './ParamForm';
import { RecentExecutions } from './RecentExecutions';
import { ErrorText } from './ErrorText';

export type AutomationApi = Pick<
  typeof realApi,
  | 'automationListDocuments'
  | 'automationDescribeDocument'
  | 'automationPlan'
  | 'automationExecute'
  | 'automationPoll'
  | 'automationListExecutions'
  | 'automationStop'
  | 'executeModeStatus'
  | 'setExecuteMode'
>;

interface Props {
  context: ContextDto | null;
  fleet: FleetDto | null;
  api: AutomationApi;
  /** Switches to Commands with the patch baseline form. */
  onOpenPatchInCommands?: () => void;
}

type View = 'runbooks' | 'executions';
type Screen = 'browse' | 'review' | 'monitor';

const PLAN_GONE = new Set(['PlanExpired', 'PlanNotFound', 'ContextInvalidated', 'ExecuteModeOff']);

/** Automation runbooks (ADR-0018): discover, plan with a form built from the document schema,
 * review, one Execute button, monitor the step timeline, cancel. It sits in the Remote execution
 * area and shares the execute mode of Commands. The plan id is the only thing sent to execute.
 * AWS and runbook text are text children only. */
export function Automation({ context, fleet, api, onOpenPatchInCommands }: Props) {
  const [view, setView] = useState<View>('runbooks');
  const [screen, setScreen] = useState<Screen>('browse');
  const [mode, setMode] = useState<{ mode: ExecModeDto; at: number } | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [doc, setDoc] = useState<AutomationDocDto | null>(null);
  const [docRef, setDocRef] = useState<AutomationDocSummaryDto | null>(null);
  const [docError, setDocError] = useState<AppErrorDto | null>(null);
  const [version, setVersion] = useState('$DEFAULT');
  const [values, setValues] = useState<Record<string, string>>({});
  const [plan, setPlan] = useState<{ plan: AutomationPlanDto; at: number } | null>(null);
  const [planError, setPlanError] = useState<AppErrorDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [execution, setExecution] = useState<AutomationExecutionDto | null>(null);
  const [live, setLive] = useState('');
  const inflight = useRef(false);

  const production = context?.production === true;
  const readOnly = context?.read_only === true;

  useEffect(() => {
    api.executeModeStatus().then(
      (m) => setMode({ mode: m, at: Date.now() }),
      () => setMode({ mode: { on: false, seconds_left: 0 }, at: Date.now() }),
    );
  }, [api]);
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, []);

  const modeLeft =
    mode?.mode.on === true
      ? Math.max(0, Math.ceil(mode.mode.seconds_left - Math.max(0, now - mode.at) / 1000))
      : 0;
  const modeOn = mode?.mode.on === true && modeLeft > 0;
  const planLeft =
    plan === null
      ? 0
      : Math.max(0, Math.ceil(plan.plan.expires_in_seconds - Math.max(0, now - plan.at) / 1000));

  const openDoc = useCallback(
    (d: AutomationDocSummaryDto, v: string) => {
      setDocRef(d);
      setDocError(null);
      setPlanError(null);
      api.automationDescribeDocument(d.api_name, v).then(
        (full) => {
          setDoc(full);
          setValues((old) =>
            Object.fromEntries(full.parameters.map((p) => [p.name, old[p.name] ?? ''])),
          );
        },
        (e: unknown) => {
          setDoc(null);
          setDocError(toAppError(e));
        },
      );
    },
    [api],
  );

  const onPlan = () => {
    if (doc === null || docRef === null || inflight.current) return;
    inflight.current = true;
    setBusy(true);
    setPlanError(null);
    api
      .automationPlan({
        document: docRef.api_name,
        version,
        parameters: doc.parameters.map((p) => ({ name: p.name, value: values[p.name] ?? '' })),
      })
      .then(
        (p) => {
          inflight.current = false;
          setBusy(false);
          setPlan({ plan: p, at: Date.now() });
          setScreen('review');
          setLive('Plan ready. Review it before you execute.');
        },
        (e: unknown) => {
          inflight.current = false;
          setBusy(false);
          setPlanError(toAppError(e));
        },
      );
  };

  const onExecute = () => {
    if (plan === null || inflight.current) return;
    inflight.current = true;
    setBusy(true);
    api.automationExecute(plan.plan.plan_id).then(
      (r) => {
        inflight.current = false;
        setBusy(false);
        setPlan(null);
        if (r.execution_id === null) {
          setNotice(r.notice ?? 'The outcome of the start is unknown.');
          setScreen('browse');
          setView('executions');
          setLive('Start outcome unknown');
          return;
        }
        setNotice(
          r.retried
            ? 'The start was repeated once with the same client token after a network error.'
            : null,
        );
        setExecution(null);
        api
          .automationPoll(r.execution_id)
          .then(setExecution, (e: unknown) => setPlanError(toAppError(e)));
        setScreen('monitor');
        setLive('Execution started');
      },
      (e: unknown) => {
        inflight.current = false;
        setBusy(false);
        const err = toAppError(e);
        setPlanError(err);
        if (PLAN_GONE.has(err.kind)) setPlan(null);
        setScreen('browse');
      },
    );
  };

  const openExecution = (id: string) => {
    setNotice(null);
    setExecution(null);
    setScreen('monitor');
    api.automationPoll(id).then(setExecution, (e: unknown) => setPlanError(toAppError(e)));
  };

  const disabledReason =
    context === null
      ? 'Select a context first'
      : readOnly
        ? 'This context is read-only'
        : !modeOn
          ? 'Execute mode is off for this context. Turn it on to plan a runbook.'
          : null;

  return (
    <section className="commands automation" aria-label="Automation">
      <div className="screen-head">
        <h2>Automation</h2>
      </div>
      <div className="sr-only" role="status" aria-live="polite" aria-atomic="true">
        {live}
      </div>
      <ModeBar
        mode={mode?.mode ?? null}
        left={modeLeft}
        production={production}
        readOnly={readOnly}
        hasContext={context !== null}
        toggle={api.setExecuteMode}
        note="Runbooks can change resources in this account and Region. The same switch as Commands."
        onMode={(m) => {
          setMode({ mode: m, at: Date.now() });
          setLive(m.on ? 'Execute mode is on' : 'Execute mode is off');
        }}
      />
      {screen === 'review' && plan !== null ? (
        <AutomationReview
          plan={plan.plan}
          fleet={context === null ? null : fleet}
          left={planLeft}
          busy={busy}
          readOnly={readOnly}
          onExecute={onExecute}
          onDiscard={() => {
            setPlan(null);
            setScreen('browse');
          }}
        />
      ) : screen === 'monitor' ? (
        <ExecutionMonitor
          key={execution?.execution_id ?? 'none'}
          execution={execution}
          production={production}
          readOnly={readOnly}
          notice={notice}
          error={planError}
          api={api}
          onExecution={setExecution}
          onOpen={openExecution}
          onBack={() => {
            setPlanError(null);
            setScreen('browse');
          }}
          announce={setLive}
        />
      ) : (
        <>
          <div role="tablist" className="tabstrip" aria-label="Automation views">
            <button
              role="tab"
              type="button"
              aria-selected={view === 'runbooks'}
              onClick={() => setView('runbooks')}
            >
              Runbooks
            </button>
            <button
              role="tab"
              type="button"
              aria-selected={view === 'executions'}
              onClick={() => setView('executions')}
            >
              Recent executions
            </button>
          </div>
          <p className="note">
            Patching with AWS-RunPatchBaseline is under Commands (it is a Run Command document).
          </p>
          {notice !== null && (
            <p role="note" className="warnbox">
              {notice}
            </p>
          )}
          {view === 'executions' ? (
            <RecentExecutions context={context} api={api} onOpen={openExecution} />
          ) : (
            <div className="auto-browse">
              <DocumentList
                context={context}
                api={api}
                selected={docRef?.api_name ?? null}
                onOpenPatchInCommands={onOpenPatchInCommands}
                onSelect={(d) => {
                  setVersion('$DEFAULT');
                  setValues({});
                  openDoc(d, '$DEFAULT');
                }}
              />
              <div className="auto-detail">
                <ErrorText error={docError} />
                {planError !== null && (
                  <div className="error" role="alert">
                    <strong>{outdatedText(planError)}</strong>
                    {planError.denied_action !== null && (
                      <>
                        {' '}
                        Denied action: <code>{planError.denied_action.action}</code>
                      </>
                    )}
                  </div>
                )}
                {doc === null || docRef === null ? (
                  <p className="empty">Select a runbook to see its parameters.</p>
                ) : (
                  <ParamForm
                    doc={doc}
                    version={version}
                    values={values}
                    fleet={context === null ? null : fleet}
                    principal={context?.principal_arn ?? ''}
                    disabledReason={disabledReason}
                    busy={busy}
                    onVersion={(v) => {
                      setVersion(v);
                      openDoc(docRef, v);
                    }}
                    onChange={(name, value) => setValues((old) => ({ ...old, [name]: value }))}
                    onPlan={onPlan}
                  />
                )}
              </div>
            </div>
          )}
        </>
      )}
    </section>
  );
}
