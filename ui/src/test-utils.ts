import { act } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { vi } from 'vitest';
import type { ContextDto } from './generated/ContextDto';
import type { FleetDto } from './generated/FleetDto';
import type { NodeDto } from './generated/NodeDto';
import type { PreflightDto } from './generated/PreflightDto';
import type { RunDto } from './generated/RunDto';
import type { SettingsDto } from './generated/SettingsDto';

type Handler = (e: { payload: unknown }) => void;

export async function emitBackendEvent(name: string, payload: unknown): Promise<void> {
  const registry = (globalThis as { __tauriHandlers?: Map<string, Set<Handler>> }).__tauriHandlers;
  await act(async () => {
    for (const h of registry?.get(name) ?? []) h({ payload });
  });
}

export const ctx = (over: Partial<ContextDto> = {}): ContextDto => ({
  profile: 'dev',
  account_id: '123456789012',
  region: 'us-east-1',
  principal_arn: 'arn:aws:sts::123456789012:assumed-role/Dev/alice',
  production: false,
  read_only: false,
  matched_pattern: null,
  demo: false,
  generation: 1,
  ...over,
});

export const node = (id: string, over: Partial<NodeDto> = {}): NodeDto => ({
  id,
  kind: 'Ec2',
  name: `web-${id}`,
  managed: true,
  readiness: 'Ready',
  not_ready_cause: null,
  agent_version: null,
  platform: null,
  ip_address: null,
  ec2_state: 'running',
  tags: {},
  cause_checklist: [],
  ...over,
});

export const fleet = (generation: number, rows: NodeDto[]): FleetDto => ({
  generation,
  rows,
  ssm_calls: 1,
  warnings: [],
});

export const run = (over: Partial<RunDto> = {}): RunDto => ({
  run_id: 's-run-1',
  kind: 'session',
  node_id: 'i-0123456789abcdef0',
  state: 'Active',
  local_port: null,
  remote_host: null,
  remote_port: null,
  session_id: null,
  detail: null,
  profile: 'dev',
  account_id: '123456789012',
  region: 'us-east-1',
  production: false,
  ...over,
});

export const okPreflight: PreflightDto = {
  findings: [],
  cli_version: '2.15.0',
  plugin_version: '1.2.800.0',
  connect_allowed: true,
};

export const settings = (over: Partial<SettingsDto> = {}): SettingsDto => ({
  production_patterns: [],
  read_only_patterns: [],
  device_code: false,
  aws_cli_path: null,
  plugin_path: null,
  refresh_minutes: 5,
  update_notice: false,
  demo_enabled: false,
  patterns_empty: false,
  ...over,
});

/** Marks an answer that the mocked command rejects with, like a failed invoke. */
export class Reject {
  constructor(readonly value: unknown) {}
}

/** Answer the start-up commands. `over` replaces answers by command name. */
export function mockBackend(over: Record<string, unknown> = {}): void {
  const answers: Record<string, unknown> = {
    list_profiles: [{ name: 'dev', kind: 'sso' }],
    get_settings: settings(),
    preflight: okPreflight,
    list_favourites: [],
    ...over,
  };
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (!(cmd in answers)) return null;
    const a = answers[cmd];
    if (a instanceof Error) throw a;
    if (a instanceof Reject) throw a.value;
    return a;
  });
}
