import { act } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { vi } from 'vitest';
import type { CommandRunDto } from './generated/CommandRunDto';
import type { ContextDto } from './generated/ContextDto';
import type { DiagnosisDto } from './generated/DiagnosisDto';
import type { FleetDto } from './generated/FleetDto';
import type { NodeDto } from './generated/NodeDto';
import type { PlanDto } from './generated/PlanDto';
import type { PreflightDto } from './generated/PreflightDto';
import type { ProfileListDto } from './generated/ProfileListDto';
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

export const DIAGNOSIS_CHECKS = [
  'ssm_read',
  'managed_listing',
  'ec2_state',
  'ping',
  'agent_version',
  'instance_profile',
  'hybrid_scope',
  'start_permission',
] as const;
const DIAGNOSIS_STATUSES = ['Clear', 'Problem', 'Unknown', 'Note'] as const;

/** A diagnosis with the 8 findings (every status word at least once) and the 7 not-checked items. */
export const diagnosis = (nodeId: string, over: Partial<DiagnosisDto> = {}): DiagnosisDto => ({
  node_id: nodeId,
  loaded_at: '2026-12-10 09:30',
  headline: { kind: 'ProblemsFound', problems: 2, message: '2 problems found in the loaded data.' },
  findings: DIAGNOSIS_CHECKS.map((check, i) => {
    const status = DIAGNOSIS_STATUSES[i % DIAGNOSIS_STATUSES.length] ?? 'Note';
    return {
      check,
      status,
      code: `code_${check}`,
      message: `Message for ${check}.`,
      why_unknown: status === 'Unknown' ? `Why ${check} is unknown.` : null,
      evidence: [{ label: `label_${check}`, value: `value_${check}` }],
      link:
        check === 'ping'
          ? 'https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-troubleshooting.html'
          : null,
    };
  }),
  not_checked: Array.from({ length: 7 }, (_, i) => `Not checked item ${i + 1}`),
  ...over,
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
  collapsed_groups: [],
  demo_enabled: false,
  patterns_empty: false,
  ...over,
});

export const PLAN_ID = '7f3a91c2-0123-4abc-8def-0123456789ab';

export const planDto = (over: Partial<PlanDto> = {}): PlanDto => ({
  plan_id: PLAN_ID,
  account_id: '123456789012',
  region: 'us-east-1',
  principal_arn: 'arn:aws:sts::123456789012:assumed-role/Dev/alice',
  production: false,
  matched_pattern: null,
  document_name: 'AWS-RunShellScript',
  document_owner: 'Amazon',
  document_version: '7',
  document_hash: '0123456789abcdef',
  document_hash_type: 'Sha256',
  platform_types: ['Linux'],
  effect_class: 'ArbitraryCode',
  parameters: [{ name: 'commands', values: ['systemctl status nginx'], redacted: false }],
  targets: [
    { id: 'i-0123456789abcdef0', name: 'web-01', platform: 'Linux', ping_status: 'Online' },
    { id: 'i-0123456789abcdef1', name: 'web-02', platform: 'Linux', ping_status: 'Online' },
  ],
  excluded: [{ id: 'mi-0123456789abcdef0', reason: 'not_online' }],
  limits: { max_concurrency: 5, max_errors: 0, timeout_seconds: 600 },
  comment: 'spiceconex:7f3a91c2',
  expires_in_seconds: 300,
  delivery_timeout_text: 'The command does not start if not delivered within this time.',
  cancel_text: 'Cancel is a request. AWS gives no guarantee that the command or process stops.',
  cloudtrail_note: 'The script is sent to AWS and may be visible in CloudTrail request data.',
  preset: null,
  ...over,
});

export const cmdRun = (over: Partial<CommandRunDto> = {}): CommandRunDto => ({
  run_id: PLAN_ID,
  state: 'Sent',
  command_id: '00000000-0000-4000-8000-000000000001',
  document_name: 'AWS-RunShellScript',
  comment: 'spiceconex:7f3a91c2',
  command_status: 'Pending',
  command_status_details: 'Pending',
  target_count: 2,
  completed_count: 0,
  error_count: 0,
  delivery_timed_out_count: 0,
  nodes: [
    {
      id: 'i-0123456789abcdef0',
      name: 'web-01',
      chip: 'running',
      terminal: false,
      not_visible_yet: false,
      status: 'InProgress',
      status_details: 'InProgress',
    },
    {
      id: 'i-0123456789abcdef1',
      name: 'web-02',
      chip: 'ok',
      terminal: true,
      not_visible_yet: false,
      status: 'Success',
      status_details: 'Success',
    },
  ],
  calls: 2,
  next_poll_seconds: 3,
  denied_action: null,
  notice: null,
  find_available: false,
  cancel_text: 'Cancel is a request. AWS gives no guarantee that the command or process stops.',
  preset: null,
  ...over,
});

/** A list_profiles answer for a config file that was read and had no skipped sections. */
export function profileList(profiles: ProfileListDto['profiles']): ProfileListDto {
  return {
    profiles,
    source_path: '/Users/test/.aws/config',
    file_state: 'read',
    skipped: [],
  };
}
/** Marks an answer that the mocked command rejects with, like a failed invoke. */
export class Reject {
  constructor(readonly value: unknown) {}
}

/** Answer the start-up commands. `over` replaces answers by command name. */
export function mockBackend(over: Record<string, unknown> = {}): void {
  const answers: Record<string, unknown> = {
    list_profiles: profileList([{ name: 'dev', kind: 'sso' }]),
    get_settings: settings(),
    preflight: okPreflight,
    list_favourites: [],
    ...over,
  };
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    if (!(cmd in answers)) return null;
    const a = answers[cmd];
    if (typeof a === 'function') return (a as (args: unknown) => unknown)(args);
    if (a instanceof Error) throw a;
    if (a instanceof Reject) throw a.value;
    return a;
  });
}
