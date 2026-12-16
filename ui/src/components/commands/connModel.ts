import type { ConnectivityPlanRequest } from '../../generated/ConnectivityPlanRequest';

export type PresetChoice = 'custom' | 'connectivity' | 'patch' | 'document';

export interface ConnRow {
  host: string;
  port: string;
}

/** What the connectivity form holds. It survives a tab switch. */
export interface ConnForm {
  selected: string[];
  rows: ConnRow[];
  concurrency: string;
  errors: string;
  timeout: string;
}

export const MAX_ROWS = 20;
export const MAX_TARGETS = 50;

export const initialConnForm: ConnForm = {
  selected: [],
  rows: [{ host: '', port: '' }],
  concurrency: '5',
  errors: '0',
  timeout: '600',
};

const DIGITS = /^[0-9]{1,7}$/;
const LABEL = /^[A-Za-z0-9_]([A-Za-z0-9_-]*[A-Za-z0-9_])?$/;
const IPV6 = /^[0-9A-Fa-f:.]{2,45}$/;

/** The same rule as the backend (criterion 1.1): the backend checks again. */
export function hostProblem(host: string): string | null {
  if (host === '') return 'Enter a host';
  if (host.length > 253) return 'At most 253 characters';
  if (host.includes(':')) {
    // The backend parses the address. This catches the common mistakes before the call.
    const colons = host.split(':').length - 1;
    return IPV6.test(host) && colons >= 2 && colons <= 7 && !host.includes(':::')
      ? null
      : 'Not a valid IPv6 address';
  }
  return host.split('.').every((l) => LABEL.test(l))
    ? null
    : 'Letters, digits, dot, dash and underscore only, no empty or dash-edged label. Enter an international name as punycode (xn--).';
}

export function portProblem(port: string): string | null {
  const t = port.trim();
  if (!/^[0-9]{1,5}$/.test(t)) return 'Whole number from 1 to 65535';
  const n = Number(t);
  return n >= 1 && n <= 65535 ? null : 'Whole number from 1 to 65535';
}

/** Field errors keyed `row-<i>-host`, `row-<i>-port`, `targets`, `rows`, `concurrency`, `errors`
 * and `timeout`. When there are none, the request. */
export function checkConnForm(
  v: ConnForm,
  production: boolean,
): { problems: Record<string, string>; request: ConnectivityPlanRequest | null } {
  const problems: Record<string, string> = {};
  if (v.selected.length === 0) problems.targets = 'Select at least one node';
  if (v.selected.length > MAX_TARGETS) problems.targets = 'Select at most 50 nodes';
  if (v.rows.length < 1 || v.rows.length > MAX_ROWS) problems.rows = 'Enter from 1 to 20 rows';
  v.rows.forEach((r, i) => {
    const h = hostProblem(r.host);
    if (h !== null) problems[`row-${i}-host`] = h;
    const p = portProblem(r.port);
    if (p !== null) problems[`row-${i}-port`] = p;
  });
  const ceiling = production ? 10 : 50;
  const conc = DIGITS.test(v.concurrency.trim()) ? Number(v.concurrency.trim()) : -1;
  if (conc < 1 || conc > ceiling) problems.concurrency = `Whole number from 1 to ${ceiling}`;
  const errs = DIGITS.test(v.errors.trim()) ? Number(v.errors.trim()) : -1;
  if (errs < 0 || errs > v.selected.length) {
    problems.errors = 'Whole number, not more than the selected nodes';
  }
  const secs = DIGITS.test(v.timeout.trim()) ? Number(v.timeout.trim()) : -1;
  if (secs < 30 || secs > 2_592_000) problems.timeout = 'Whole seconds from 30 to 2592000';
  if (Object.keys(problems).length > 0) return { problems, request: null };
  return {
    problems,
    request: {
      node_ids: v.selected,
      rows: v.rows.map((r) => ({ host: r.host, port: Number(r.port.trim()) })),
      max_concurrency: conc,
      max_errors: errs,
      timeout_seconds: secs,
    },
  };
}
