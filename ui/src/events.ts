// Backend events (docs/10 section 6). Payload types are the generated display types.
import { listen } from '@tauri-apps/api/event';
import type { ContextDto } from './generated/ContextDto';
import type { FleetDto } from './generated/FleetDto';
import type { RunDto } from './generated/RunDto';
import type { SigninProgressEvent } from './generated/SigninProgressEvent';
import type { TerminalDataEvent } from './generated/TerminalDataEvent';

export interface Handlers {
  contextChanged: (c: ContextDto | null) => void;
  fleetLoaded: (f: FleetDto) => void;
  runStateChanged: (runs: RunDto[]) => void;
  terminalData: (e: TerminalDataEvent) => void;
  signinProgress: (e: SigninProgressEvent) => void;
  warning: (text: string) => void;
  quitRequested: (runs: RunDto[]) => void;
}

/** Subscribe to every event. Returns a function that removes all subscriptions. */
export async function subscribe(h: Handlers): Promise<() => void> {
  const offs = await Promise.all([
    listen<ContextDto | null>('context_changed', (e) => h.contextChanged(e.payload)),
    listen<FleetDto>('fleet_loaded', (e) => h.fleetLoaded(e.payload)),
    listen<RunDto[]>('run_state_changed', (e) => h.runStateChanged(e.payload)),
    listen<TerminalDataEvent>('terminal_data', (e) => h.terminalData(e.payload)),
    listen<SigninProgressEvent>('signin_progress', (e) => h.signinProgress(e.payload)),
    listen<string>('warning', (e) => h.warning(e.payload)),
    listen<RunDto[]>('quit_requested', (e) => h.quitRequested(e.payload)),
  ]);
  return () => {
    for (const off of offs) off();
  };
}
