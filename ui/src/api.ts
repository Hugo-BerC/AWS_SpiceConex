// Typed wrappers over the closed list of backend commands (docs/10 section 6), one function per
// command. Types come from `src/generated/` (ts-rs). No other module calls `invoke`.
import { invoke } from '@tauri-apps/api/core';
import type { AppErrorDto } from './generated/AppErrorDto';
import type { AuditVerifyDto } from './generated/AuditVerifyDto';
import type { ContextDto } from './generated/ContextDto';
import type { FavouriteDto } from './generated/FavouriteDto';
import type { FleetDto } from './generated/FleetDto';
import type { OpenResultDto } from './generated/OpenResultDto';
import type { PreflightDto } from './generated/PreflightDto';
import type { ProfileDto } from './generated/ProfileDto';
import type { SettingsDto } from './generated/SettingsDto';
import type { SettingsInput } from './generated/SettingsInput';
import type { TunnelRequest } from './generated/TunnelRequest';

export const api = {
  listProfiles: () => invoke<ProfileDto[]>('list_profiles'),
  selectContext: (profile: string, region: string) =>
    invoke<ContextDto>('select_context', { profile, region }),
  signIn: (profile: string) => invoke<null>('sign_in', { profile }),
  loadFleet: (refresh: boolean) => invoke<FleetDto | null>('load_fleet', { refresh }),
  openSession: (nodeIds: string[], reason: string | null) =>
    invoke<OpenResultDto>('open_session', { node_ids: nodeIds, reason }),
  openTunnel: (request: TunnelRequest) => invoke<OpenResultDto>('open_tunnel', { request }),
  confirm: (confirmationToken: string, typedText: string | null) =>
    invoke<OpenResultDto>('confirm', {
      confirmation_token: confirmationToken,
      typed_text: typedText,
    }),
  stop: (runId: string) => invoke<boolean>('stop', { run_id: runId }),
  stopAll: (quit: boolean) => invoke<null>('stop_all', { quit }),
  terminalInput: (runId: string, data: string) =>
    invoke<null>('terminal_input', { run_id: runId, data }),
  terminalResize: (runId: string, rows: number, cols: number) =>
    invoke<null>('terminal_resize', { run_id: runId, rows, cols }),
  listFavourites: () => invoke<FavouriteDto[]>('list_favourites'),
  saveFavourite: (name: string, request: TunnelRequest) =>
    invoke<null>('save_favourite', { name, request }),
  deleteFavourite: (name: string) => invoke<null>('delete_favourite', { name }),
  preflight: () => invoke<PreflightDto>('preflight'),
  getSettings: () => invoke<SettingsDto>('get_settings'),
  setSettings: (input: SettingsInput) => invoke<SettingsDto>('set_settings', { input }),
  verifyAudit: () => invoke<AuditVerifyDto>('verify_audit'),
} as const;

/** Normalise whatever `invoke` rejected with into the error display type. */
export function toAppError(e: unknown): AppErrorDto {
  if (typeof e === 'object' && e !== null && 'user_message' in e && 'kind' in e) {
    return e as AppErrorDto;
  }
  return {
    kind: 'Internal',
    user_message: 'Unexpected error',
    detail_redacted: '',
    denied_action: null,
    recoverable: false,
  };
}
