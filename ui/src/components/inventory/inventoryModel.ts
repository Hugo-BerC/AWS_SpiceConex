// Pure helpers of the Inventory screen: columns, search, sort, CSV, clipboard and download.
import type { InventoryRowDto } from '../../generated/InventoryRowDto';

export interface Column {
  id: string;
  label: string;
  /** Text of the cell, '' when empty. */
  value: (r: InventoryRowDto) => string;
  /** Kept narrow in the table; long text is cut with an ellipsis and shown in full as a title. */
  width: 'sm' | 'md' | 'lg';
}

export const BASE_COLUMNS: Column[] = [
  { id: 'resourceName', label: 'Name', value: (r) => r.resource_name ?? '', width: 'md' },
  { id: 'resourceId', label: 'Resource ID', value: (r) => r.resource_id, width: 'md' },
  { id: 'accountId', label: 'Account', value: (r) => r.account_id, width: 'sm' },
  { id: 'awsRegion', label: 'Region', value: (r) => r.region, width: 'sm' },
  { id: 'resourceType', label: 'Type', value: (r) => r.resource_type, width: 'md' },
  { id: 'tags', label: 'Tags', value: (r) => r.tags.join(', '), width: 'lg' },
];

/** `configuration.state.name` is shown as `state.name`. */
export function fieldLabel(path: string): string {
  return path.replace(/^configuration\./, '');
}

/** Columns for the chosen configuration fields. Values come in the order of `fields`. */
export function fieldColumns(fields: string[]): Column[] {
  return fields.map((f, i) => ({
    id: f,
    label: fieldLabel(f),
    value: (r) => r.values[i] ?? '',
    width: 'md',
  }));
}

export function filterRows(rows: InventoryRowDto[], cols: Column[], query: string) {
  const q = query.trim().toLowerCase();
  if (q === '') return rows;
  return rows.filter((r) => cols.some((c) => c.value(r).toLowerCase().includes(q)));
}

export interface Sort {
  col: string;
  dir: 'asc' | 'desc';
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export function sortRows(rows: InventoryRowDto[], cols: Column[], sort: Sort | null) {
  const c = sort === null ? undefined : cols.find((x) => x.id === sort.col);
  if (c === undefined || sort === null) return rows;
  const sign = sort.dir === 'asc' ? 1 : -1;
  return [...rows].sort((a, b) => {
    const x = c.value(a);
    const y = c.value(b);
    // Empty cells go last in both directions.
    if (x === '' && y !== '') return 1;
    if (y === '' && x !== '') return -1;
    return sign * collator.compare(x, y);
  });
}

/** One CSV cell. A cell that a spreadsheet would run as a formula gets a leading quote. */
function cell(v: string): string {
  const safe = /^[=+\-@\t\r]/.test(v) ? `'${v}` : v;
  return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

export function toCsv(rows: InventoryRowDto[], cols: Column[]): string {
  const lines = [cols.map((c) => cell(c.label)).join(',')];
  for (const r of rows) lines.push(cols.map((c) => cell(c.value(r))).join(','));
  return `${lines.join('\r\n')}\r\n`;
}

export async function copyText(text: string): Promise<boolean> {
  const clip = navigator.clipboard as Clipboard | undefined;
  if (clip === undefined) return false;
  try {
    await clip.writeText(text);
    return true;
  } catch {
    return false;
  }
}

/** Save `text` through the webview's download of a local blob URL. Nothing leaves the machine. */
export function downloadText(name: string, text: string, type: string): void {
  if (typeof URL.createObjectURL !== 'function') return;
  const url = URL.createObjectURL(new Blob([text], { type }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.rel = 'noopener';
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** A file name part from untrusted text: letters, digits, dot, dash and underscore only. */
export function safeName(s: string): string {
  return s.replace(/[^A-Za-z0-9._-]+/g, '_').slice(0, 80) || 'item';
}
