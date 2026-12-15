import type { PatchPlanRequest } from '../../generated/PatchPlanRequest';

export type PatchOperation = 'Scan' | 'Install';
export type RebootOption = 'NoReboot' | 'RebootIfNeeded';
/** What the patch form holds. It survives a tab switch. */
export interface PatchForm {
  selected: string[];
  operation: PatchOperation;
  reboot: RebootOption;
  installOverride: string;
  baselineOverride: string;
  concurrency: string;
  errors: string;
  timeout: string;
}
export const initialPatchForm: PatchForm = {
  selected: [],
  operation: 'Scan',
  reboot: 'NoReboot',
  installOverride: '',
  baselineOverride: '',
  concurrency: '5',
  errors: '0',
  timeout: '600',
};
const DIGITS = /^[0-9]{1,7}$/;
const MAX_OVERRIDE = 16 * 1024;
// eslint-disable-next-line no-control-regex -- the point is to find control characters
const CONTROL = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/;

/** Field errors and, when there are none, the request. The backend checks everything again. */
export function checkPatchForm(
  v: PatchForm,
  production: boolean,
): { problems: Record<string, string>; request: PatchPlanRequest | null } {
  const problems: Record<string, string> = {};
  if (v.selected.length === 0) problems.targets = 'Select at least one node';
  if (v.selected.length > 50) problems.targets = 'Select at most 50 nodes';
  for (const [key, text] of [
    ['installOverride', v.installOverride],
    ['baselineOverride', v.baselineOverride],
  ] as const) {
    if (text.length > MAX_OVERRIDE) problems[key] = 'At most 16 KiB';
    else if (CONTROL.test(text)) problems[key] = 'Control characters are not allowed';
  }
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
  const text = (t: string) => (t.trim() === '' ? null : t);
  return {
    problems,
    request: {
      node_ids: v.selected,
      operation: v.operation,
      reboot_option: v.reboot,
      install_override_list: text(v.installOverride),
      baseline_override: text(v.baselineOverride),
      max_concurrency: conc,
      max_errors: errs,
      timeout_seconds: secs,
    },
  };
}
