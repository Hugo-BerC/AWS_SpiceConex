// Display state only (docs/10): no credential, token or session response ever enters it.
// A context change clears everything that belongs to the old context.
import type { AppErrorDto } from './generated/AppErrorDto';
import type { CommandRunDto } from './generated/CommandRunDto';
import type { AuditStatusDto } from './generated/AuditStatusDto';
import type { ConfirmationRequiredDto } from './generated/ConfirmationRequiredDto';
import type { ContextDto } from './generated/ContextDto';
import type { FleetDto } from './generated/FleetDto';
import type { PlanDto } from './generated/PlanDto';
import type { PreflightDto } from './generated/PreflightDto';
import type { ProfileDto } from './generated/ProfileDto';
import type { ProfileListDto } from './generated/ProfileListDto';
import type { RunDto } from './generated/RunDto';
import type { SettingsDto } from './generated/SettingsDto';
import { initialForm, type FormValues } from './components/commands/formValues';
import { initialConnForm, type ConnForm, type PresetChoice } from './components/commands/connModel';
import { initialDocForm, type DocForm } from './components/commands/docModel';
import type { ConnectivityRowDto } from './generated/ConnectivityRowDto';
import { initialPatchForm, type PatchForm } from './components/commands/patchModel';

export type Tab =
  | 'fleet'
  | 'sessions'
  | 'tunnels'
  | 'commands'
  | 'automation'
  | 'disks'
  | 'rds'
  | 'aurora'
  | 'efs'
  | 'fsx'
  | 'ebs'
  | 'dynamodb'
  | 's3'
  | 'route53'
  | 'cloudfront'
  | 'acm'
  | 'ecs'
  | 'eks'
  | 'inventory'
  | 'preflight'
  | 'settings';

/** Run Command screens (docs/design/run-command-ui.md). Display data only: the plan and the run
 * are the backend's display models, and the plan id is the only thing that goes back to execute. */
export type ExecScreen = 'form' | 'review' | 'monitor';
export interface ExecUi {
  screen: ExecScreen;
  plan: PlanDto | null;
  /** Milliseconds since the epoch when the plan arrived, for its expiry countdown. */
  planAt: number;
  run: CommandRunDto | null;
  /** False after Stop monitoring or Back: the command may still run on AWS. */
  monitoring: boolean;
  /** What the plan form holds. It survives a tab switch, so a long script is not lost. */
  form: FormValues;
  /** Which form is shown: a custom command or the connectivity check preset. */
  choice: PresetChoice;
  /** What the connectivity form holds. */
  conn: ConnForm;
  /** What the patch baseline form holds. */
  patch: PatchForm;
  /** What the Any SSM document form holds. */
  docForm: DocForm;
  /** The decoded rows of the connectivity plan or run, for the results table. */
  presetRows: ConnectivityRowDto[] | null;
  /** Why the plan can no longer be executed (expired, targets changed, account changed, ...). */
  outdated: AppErrorDto | null;
}
export const initialExec: ExecUi = {
  screen: 'form',
  plan: null,
  planAt: 0,
  run: null,
  monitoring: false,
  form: initialForm,
  choice: 'custom',
  conn: initialConnForm,
  patch: initialPatchForm,
  docForm: initialDocForm,
  presetRows: null,
  outdated: null,
};

export interface State {
  context: ContextDto | null;
  profiles: ProfileDto[];
  /** How profile discovery went (path read, skipped sections). Null until the first answer. */
  discovery: ProfileListDto | null;
  /** The last `list_profiles` failure. Kept until a list loads: it is not an ordinary error, so a
   * context change or Dismiss does not hide why the profile list is empty. */
  profilesError: AppErrorDto | null;
  fleet: FleetDto | null;
  selection: string[];
  runs: RunDto[];
  /** Whether the audit log works. Not ok means a degraded start: Access and Execute are closed. */
  audit: AuditStatusDto | null;
  /** Instance Name tags seen in loaded fleets of this context, by instance ID, so a run keeps its
   * name after a fleet reload. Display text only (already redacted by the backend). */
  names: Record<string, string>;
  errors: AppErrorDto[];
  warnings: string[];
  preflight: PreflightDto | null;
  settings: SettingsDto | null;
  confirmation: ConfirmationRequiredDto | null;
  quit: RunDto[] | null;
  signIn: string | null;
  tab: Tab;
  activeRun: string | null;
  exec: ExecUi;
}

export const initialState: State = {
  context: null,
  profiles: [],
  discovery: null,
  profilesError: null,
  fleet: null,
  selection: [],
  runs: [],
  audit: null,
  names: {},
  errors: [],
  warnings: [],
  preflight: null,
  settings: null,
  confirmation: null,
  quit: null,
  signIn: null,
  tab: 'fleet',
  activeRun: null,
  exec: initialExec,
};

export type Action =
  | { type: 'profiles'; list: ProfileListDto }
  | { type: 'profiles_error'; error: AppErrorDto }
  | { type: 'context_changed'; context: ContextDto | null }
  | { type: 'fleet_loaded'; fleet: FleetDto }
  | { type: 'select'; ids: string[] }
  | { type: 'runs'; runs: RunDto[] }
  | { type: 'audit'; status: AuditStatusDto | null }
  | { type: 'add_runs'; runs: RunDto[] }
  | { type: 'error'; error: AppErrorDto }
  | { type: 'dismiss_errors' }
  | { type: 'warning'; text: string }
  | { type: 'preflight'; report: PreflightDto }
  | { type: 'settings'; settings: SettingsDto }
  | { type: 'confirmation'; confirmation: ConfirmationRequiredDto | null }
  | { type: 'quit'; runs: RunDto[] | null }
  | { type: 'signin'; state: string | null }
  | { type: 'tab'; tab: Tab }
  | { type: 'active_run'; runId: string | null }
  | { type: 'exec_form'; form: FormValues }
  | { type: 'exec_choice'; choice: PresetChoice }
  | { type: 'exec_conn_form'; conn: ConnForm }
  | { type: 'exec_patch_form'; patch: PatchForm }
  | { type: 'exec_doc_form'; docForm: DocForm }
  | { type: 'exec_planned'; plan: PlanDto; at: number }
  | { type: 'exec_started'; run: CommandRunDto }
  | { type: 'exec_run'; run: CommandRunDto }
  | { type: 'exec_outdated'; error: AppErrorDto }
  | { type: 'exec_screen'; screen: ExecScreen }
  | { type: 'exec_monitoring'; on: boolean }
  | { type: 'exec_discard' }
  | { type: 'exec_clear_run' };

/** A run counts as running (badges, lists) only while it is Starting, Active or Ready. Ended and
 * Failed runs stay in the backend registry and the audit log, not in the live counters. */
export function isLiveRun(state: string): boolean {
  return state === 'Starting' || state === 'Active' || state === 'Ready';
}

/** Number of live runs of one kind, for the rail badges. */
export function liveCount(runs: RunDto[], kind: 'session' | 'tunnel'): number {
  return runs.filter((r) => r.kind === kind && isLiveRun(r.state)).length;
}

const MAX_ERRORS = 5;
const MAX_WARNINGS = 20;

export function reducer(s: State, a: Action): State {
  switch (a.type) {
    case 'profiles':
      return { ...s, profiles: a.list.profiles, discovery: a.list, profilesError: null };
    case 'profiles_error':
      return { ...s, profilesError: a.error };
    case 'context_changed':
      // Switching context clears data (product rule). Runs come back with the next run list.
      return {
        ...s,
        context: a.context,
        fleet: null,
        selection: [],
        runs: [],
        names: {},
        errors: [],
        confirmation: null,
        activeRun: null,
        exec: initialExec,
      };
    case 'fleet_loaded':
      // A late result of an older context is dropped.
      if (s.context === null || a.fleet.generation !== s.context.generation) return s;
      return {
        ...s,
        fleet: a.fleet,
        selection: [],
        names: {
          ...s.names,
          ...Object.fromEntries(
            a.fleet.rows.flatMap((r) => (r.name === null || r.name === '' ? [] : [[r.id, r.name]])),
          ),
        },
      };
    case 'select':
      return { ...s, selection: a.ids };
    case 'audit':
      return { ...s, audit: a.status };
    case 'runs':
      return {
        ...s,
        runs: a.runs,
        activeRun: a.runs.some((r) => r.run_id === s.activeRun) ? s.activeRun : null,
      };
    case 'add_runs': {
      const ids = new Set(a.runs.map((r) => r.run_id));
      return { ...s, runs: [...s.runs.filter((r) => !ids.has(r.run_id)), ...a.runs] };
    }
    case 'error':
      return { ...s, errors: [a.error, ...s.errors].slice(0, MAX_ERRORS) };
    case 'dismiss_errors':
      return { ...s, errors: [] };
    case 'warning':
      return { ...s, warnings: [a.text, ...s.warnings].slice(0, MAX_WARNINGS) };
    case 'preflight':
      return { ...s, preflight: a.report };
    case 'settings':
      return { ...s, settings: a.settings };
    case 'confirmation':
      return { ...s, confirmation: a.confirmation };
    case 'quit':
      return { ...s, quit: a.runs };
    case 'signin':
      // selecting is set by the app between the CLI exit and the end of the context selection.
      return {
        ...s,
        signIn: a.state === 'started' || a.state === 'selecting' ? a.state : null,
      };
    case 'tab':
      return { ...s, tab: a.tab };
    case 'active_run':
      return { ...s, activeRun: a.runId };
    case 'exec_form':
      return { ...s, exec: { ...s.exec, form: a.form } };
    case 'exec_choice':
      return { ...s, exec: { ...s.exec, choice: a.choice } };
    case 'exec_conn_form':
      return { ...s, exec: { ...s.exec, conn: a.conn } };
    case 'exec_patch_form':
      return { ...s, exec: { ...s.exec, patch: a.patch } };
    case 'exec_doc_form':
      return { ...s, exec: { ...s.exec, docForm: a.docForm } };
    case 'exec_planned':
      return {
        ...s,
        exec: {
          ...s.exec,
          screen: 'review',
          plan: a.plan,
          planAt: a.at,
          presetRows: a.plan.preset?.rows ?? null,
          outdated: null,
        },
      };
    case 'exec_started':
      // The plan is used up: the backend removed it before sending.
      return {
        ...s,
        exec: { ...s.exec, screen: 'monitor', plan: null, run: a.run, monitoring: true },
      };
    case 'exec_run':
      return { ...s, exec: { ...s.exec, run: a.run } };
    case 'exec_outdated':
      return { ...s, exec: { ...s.exec, plan: null, outdated: a.error } };
    case 'exec_screen':
      return {
        ...s,
        exec: {
          ...s.exec,
          screen: a.screen,
          monitoring: a.screen === 'monitor' && s.exec.run !== null,
        },
      };
    case 'exec_monitoring':
      return { ...s, exec: { ...s.exec, monitoring: a.on } };
    case 'exec_discard':
      return { ...s, exec: { ...s.exec, screen: 'form', plan: null, outdated: null } };
    case 'exec_clear_run':
      return {
        ...s,
        exec: { ...s.exec, screen: 'form', run: null, monitoring: false, presetRows: null },
      };
  }
}

/** Connect actions are allowed with a context, a clean preflight and no read-only marker. */
export function connectBlockedReason(s: State): string | null {
  if (s.audit !== null && !s.audit.ok) {
    return 'Audit log unavailable: Access is closed until the audit log is archived';
  }
  if (s.context === null) return 'Select a context first';
  if (s.context.read_only) return 'This context is read-only';
  if (s.preflight !== null && !s.preflight.connect_allowed) {
    return 'Preflight found a problem. Fix it on the Preflight screen';
  }
  return null;
}
