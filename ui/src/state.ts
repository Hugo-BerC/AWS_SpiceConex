// Display state only (docs/10): no credential, token or session response ever enters it.
// A context change clears everything that belongs to the old context.
import type { AppErrorDto } from './generated/AppErrorDto';
import type { ConfirmationRequiredDto } from './generated/ConfirmationRequiredDto';
import type { ContextDto } from './generated/ContextDto';
import type { FleetDto } from './generated/FleetDto';
import type { PreflightDto } from './generated/PreflightDto';
import type { ProfileDto } from './generated/ProfileDto';
import type { RunDto } from './generated/RunDto';
import type { SettingsDto } from './generated/SettingsDto';

export type Tab = 'fleet' | 'sessions' | 'tunnels' | 'preflight' | 'settings';

export interface State {
  context: ContextDto | null;
  profiles: ProfileDto[];
  fleet: FleetDto | null;
  selection: string[];
  runs: RunDto[];
  errors: AppErrorDto[];
  warnings: string[];
  preflight: PreflightDto | null;
  settings: SettingsDto | null;
  confirmation: ConfirmationRequiredDto | null;
  quit: RunDto[] | null;
  signIn: string | null;
  tab: Tab;
  activeRun: string | null;
}

export const initialState: State = {
  context: null,
  profiles: [],
  fleet: null,
  selection: [],
  runs: [],
  errors: [],
  warnings: [],
  preflight: null,
  settings: null,
  confirmation: null,
  quit: null,
  signIn: null,
  tab: 'fleet',
  activeRun: null,
};

export type Action =
  | { type: 'profiles'; profiles: ProfileDto[] }
  | { type: 'context_changed'; context: ContextDto | null }
  | { type: 'fleet_loaded'; fleet: FleetDto }
  | { type: 'select'; ids: string[] }
  | { type: 'runs'; runs: RunDto[] }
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
  | { type: 'active_run'; runId: string | null };

const MAX_ERRORS = 5;
const MAX_WARNINGS = 20;

export function reducer(s: State, a: Action): State {
  switch (a.type) {
    case 'profiles':
      return { ...s, profiles: a.profiles };
    case 'context_changed':
      // Switching context clears data (product rule). Runs come back with the next run list.
      return {
        ...s,
        context: a.context,
        fleet: null,
        selection: [],
        runs: [],
        errors: [],
        confirmation: null,
        activeRun: null,
      };
    case 'fleet_loaded':
      // A late result of an older context is dropped.
      if (s.context === null || a.fleet.generation !== s.context.generation) return s;
      return { ...s, fleet: a.fleet, selection: [] };
    case 'select':
      return { ...s, selection: a.ids };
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
      return { ...s, signIn: a.state === 'started' ? 'started' : null };
    case 'tab':
      return { ...s, tab: a.tab };
    case 'active_run':
      return { ...s, activeRun: a.runId };
  }
}

/** Connect actions are allowed with a context, a clean preflight and no read-only marker. */
export function connectBlockedReason(s: State): string | null {
  if (s.context === null) return 'Select a context first';
  if (s.context.read_only) return 'This context is read-only';
  if (s.preflight !== null && !s.preflight.connect_allowed) {
    return 'Preflight found a problem. Fix it on the Preflight screen';
  }
  return null;
}
