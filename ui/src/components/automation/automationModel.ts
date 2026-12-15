// Pure helpers of the Automation screen (ADR-0018). The backend validates every value again; the
// checks here only give early, field-level messages.
import type { AutomationParamSpecDto } from '../../generated/AutomationParamSpecDto';
import type { ChipState } from '../StateChip';

export const ASSUME_ROLE = 'AutomationAssumeRole';

/** Execution statuses the status filter offers (AWS API reference, AutomationExecutionStatus). */
export const FILTER_STATUSES = [
  'Pending',
  'InProgress',
  'Waiting',
  'Success',
  'TimedOut',
  'Cancelling',
  'Cancelled',
  'Failed',
  'PendingApproval',
  'RunbookInProgress',
  'CompletedWithSuccess',
  'CompletedWithFailure',
] as const;

export type Owner = 'self' | 'amazon' | 'shared' | 'public' | 'thirdparty' | 'all';
export const OWNERS: { id: Owner; label: string }[] = [
  { id: 'self', label: 'Owned by me' },
  { id: 'amazon', label: 'Amazon' },
  { id: 'shared', label: 'Shared with me' },
  { id: 'public', label: 'Public' },
  { id: 'thirdparty', label: 'Third party' },
  { id: 'all', label: 'All' },
];
/** True when a text looks for patching, so the page can point at AWS-RunPatchBaseline. */
export const mentionsPatch = (text: string) => /patch/i.test(text);

/** Normalised chip of an execution or step status. The AWS string is always shown beside it. */
export function chipState(chip: string): ChipState {
  switch (chip) {
    case 'ok':
      return 'ready';
    case 'running':
      return 'starting';
    case 'failed':
      return 'failed';
    case 'cancelled':
      return 'ended';
    default:
      return 'unknown';
  }
}

export function isListKind(kind: string): boolean {
  return kind === 'string_list' || kind === 'instance_id_list';
}

export function isJsonKind(kind: string): boolean {
  return kind === 'map_list' || kind === 'string_map';
}

/** What the input shows for a type, so the user knows the expected form. */
export function kindHint(kind: string): string {
  switch (kind) {
    case 'string_list':
      return 'List: one item per line.';
    case 'instance_id_list':
      return 'Instance IDs: one per line, or pick from the fleet.';
    case 'instance_id':
      return 'Instance ID: type it or pick from the fleet.';
    case 'map_list':
      return 'JSON array of objects, for example [{"Key":"Value"}].';
    case 'string_map':
      return 'JSON object, for example {"Key":["Value"]}.';
    case 'boolean':
      return 'true or false.';
    case 'integer':
      return 'Whole number.';
    default:
      return '';
  }
}

const INSTANCE = /^(i-[0-9a-zA-Z_]{8}|i-[0-9a-zA-Z_]{17}|mi-[0-9a-zA-Z_]{17})$/;

function patternError(p: AutomationParamSpecDto, item: string): string | null {
  if (p.allowed_values.length > 0 && !p.allowed_values.includes(item)) {
    return `Must be one of: ${p.allowed_values.join(', ')}`;
  }
  if (p.allowed_pattern !== null) {
    let re: RegExp | null;
    try {
      re = new RegExp(p.allowed_pattern);
    } catch {
      // A pattern JavaScript cannot read is checked by the backend and AWS.
      re = null;
    }
    if (re !== null && !re.test(item)) return `Does not match the allowed pattern`;
  }
  return null;
}

/** Field-level message for a value, or null. A blank value is valid when a default exists. */
export function validateValue(p: AutomationParamSpecDto, value: string): string | null {
  if (value.trim() === '') return p.required ? 'Required' : null;
  switch (p.kind) {
    case 'boolean':
      return /^(true|false)$/i.test(value.trim()) ? null : 'Must be true or false';
    case 'integer':
      return /^-?\d+$/.test(value.trim())
        ? patternError(p, String(Number(value.trim())))
        : 'Must be a whole number';
    case 'instance_id':
      return INSTANCE.test(value.trim()) ? null : 'Not a valid instance ID';
    case 'instance_id_list':
    case 'string_list': {
      const items = listItems(value);
      if (items.length === 0) return 'Needs at least one item';
      for (const i of items) {
        if (p.kind === 'instance_id_list' && !INSTANCE.test(i))
          return `Not a valid instance ID: ${i}`;
        if (p.kind === 'string_list') {
          const e = patternError(p, i);
          if (e !== null) return e;
        }
      }
      return null;
    }
    case 'map_list':
    case 'string_map': {
      let v: unknown;
      try {
        v = JSON.parse(value);
      } catch {
        return 'Must be valid JSON';
      }
      if (p.kind === 'map_list') {
        const ok =
          Array.isArray(v) &&
          v.every((x) => typeof x === 'object' && x !== null && !Array.isArray(x));
        return ok ? null : 'Must be a JSON array of objects';
      }
      return typeof v === 'object' && v !== null && !Array.isArray(v)
        ? null
        : 'Must be a JSON object';
    }
    default:
      return patternError(p, value.replace(/[\r\n]+$/, ''));
  }
}

export function listItems(value: string): string[] {
  return value
    .split(/\r\n|\r|\n/)
    .map((s) => s.trim())
    .filter((s) => s !== '');
}

/** Add an instance ID to a value of an instance parameter. */
export function addInstance(kind: string, value: string, id: string): string {
  if (kind === 'instance_id') return id;
  const items = listItems(value);
  if (items.includes(id)) return value;
  return [...items, id].join('\n');
}

export function filterDocs<T extends { name: string }>(docs: T[], text: string): T[] {
  const q = text.trim().toLowerCase();
  if (q === '') return docs;
  return docs.filter((d) => d.name.toLowerCase().includes(q));
}

/** `2026-12-14T10:00:00Z` as `2026-12-14 10:00:00 UTC`. */
export function when(t: string | null): string {
  if (t === null || t === '') return '';
  return t.replace('T', ' ').replace(/Z$/, ' UTC');
}
