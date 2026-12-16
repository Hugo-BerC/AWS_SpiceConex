import type { AutomationDocDto } from '../../generated/AutomationDocDto';
import type { AutomationDocSummaryDto } from '../../generated/AutomationDocSummaryDto';
import type { DocumentPlanRequest } from '../../generated/DocumentPlanRequest';
import type { NodeDto } from '../../generated/NodeDto';
import { validateValue } from '../automation/automationModel';
/** What the "Any SSM document" form holds. It survives a tab switch. */
export interface DocForm {
  /** The document picked from the list, with the name to call it by. */
  ref: AutomationDocSummaryDto | null;
  /** Its parameter schema, as the backend described it. */
  doc: AutomationDocDto | null;
  version: string;
  /** Parameter values as typed. A blank value takes the document default. */
  values: Record<string, string>;
  selected: string[];
  concurrency: string;
  errors: string;
  timeout: string;
}
export const initialDocForm: DocForm = {
  ref: null,
  doc: null,
  version: '$DEFAULT',
  values: {},
  selected: [],
  concurrency: '5',
  errors: '0',
  timeout: '600',
};
const DIGITS = /^[0-9]{1,7}$/;
/** Why a node cannot run the document, or null. A node with no platform text is left to the
 * backend, which excludes it at plan time. */
export function platformReason(doc: AutomationDocDto | null, n: NodeDto): string | null {
  if (doc === null || doc.platform_types.length === 0) return null;
  const p = (n.platform ?? '').toLowerCase();
  if (doc.platform_types.some((t) => t.toLowerCase() === p)) return null;
  return `platform ${n.platform ?? 'unknown'} is not supported by this document (${doc.platform_types.join(', ')})`;
}
/** Field errors and, when there are none, the request. The backend checks everything again. */
export function checkDocForm(
  v: DocForm,
  production: boolean,
): { problems: Record<string, string>; request: DocumentPlanRequest | null } {
  const problems: Record<string, string> = {};
  if (v.ref === null || v.doc === null) problems.document = 'Choose a document';
  if (v.selected.length === 0) problems.targets = 'Select at least one node';
  if (v.selected.length > 50) problems.targets = 'Select at most 50 nodes';
  for (const p of v.doc?.parameters ?? []) {
    const e = validateValue(p, v.values[p.name] ?? '');
    if (e !== null) problems[`param-${p.name}`] = `${p.name}: ${e}`;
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
  if (Object.keys(problems).length > 0 || v.ref === null || v.doc === null) {
    return { problems, request: null };
  }
  return {
    problems,
    request: {
      document: v.ref.api_name,
      version: v.version,
      node_ids: v.selected,
      parameters: v.doc.parameters.map((p) => ({ name: p.name, value: v.values[p.name] ?? '' })),
      max_concurrency: conc,
      max_errors: errs,
      timeout_seconds: secs,
    },
  };
}
