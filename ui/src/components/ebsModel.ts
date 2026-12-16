import type { EbsVolumeDto } from '../generated/EbsVolumeDto';
/** A dashboard holds this many volumes at most (the backend refuses more). */
export const MAX_DASHBOARD_VOLUMES = 20;
/** Parts one label can have. The backend refuses a larger number. */
export const MAX_PARTS = 99;
export type Filter = 'all' | 'attached' | 'unattached' | 'gp2' | 'problems';
export type DashMode = 'split' | 'per-instance';
export interface DashItem {
  /** An instance ID or a filter word: the middle of the name. */
  label: string;
  part: number;
  name: string;
  volumeIds: string[];
}
/** The name the backend gives a bulk dashboard: `SpiceConex-EBS-<instance or filter>-<n>`. */
export const dashboardName = (label: string, part: number) => `SpiceConex-EBS-${label}-${part}`;
function chunks<T>(items: T[], size: number): T[][] {
  const out: T[][] = [];
  for (let i = 0; i < items.length; i += size) out.push(items.slice(i, i + size));
  return out;
}
/** Dashboards for the chosen volumes. `split` puts them in dashboards of up to 20, named after the
 * one instance they all belong to or after `labelHint` (the filter they came from, or
 * `selection`). `per-instance` makes one dashboard (or more, over 20 volumes) per instance, and
 * one `unattached` group for volumes that are not attached. Volumes are sorted by ID, so the same
 * choice keeps its names. */
export function planDashboards(
  chosen: EbsVolumeDto[],
  mode: DashMode,
  labelHint: string,
): DashItem[] {
  const sorted = [...chosen].sort((a, b) => a.id.localeCompare(b.id));
  const groups = new Map<string, EbsVolumeDto[]>();
  if (mode === 'per-instance') {
    for (const v of sorted) {
      const key = v.instance_ids[0] ?? 'unattached';
      groups.set(key, [...(groups.get(key) ?? []), v]);
    }
  } else {
    const instances = new Set(sorted.map((v) => v.instance_ids.join(',')));
    const only = sorted[0]?.instance_ids[0];
    const label =
      instances.size === 1 && only !== undefined && sorted[0]?.instance_ids.length === 1
        ? only
        : labelHint;
    if (sorted.length > 0) groups.set(label, sorted);
  }
  const items: DashItem[] = [];
  for (const [label, volumes] of groups) {
    chunks(volumes, MAX_DASHBOARD_VOLUMES).forEach((part, i) => {
      items.push({
        label,
        part: i + 1,
        name: dashboardName(label, i + 1),
        volumeIds: part.map((v) => v.id),
      });
    });
  }
  return items;
}
/** A reason the plan cannot be made, or null. */
export function planProblem(items: DashItem[]): string | null {
  if (items.length === 0) return 'Select at least one volume';
  if (items.some((i) => i.part > MAX_PARTS))
    return `A dashboard name has at most ${MAX_PARTS} parts`;
  return null;
}
export const FILTER_WORDS: readonly Filter[] = ['all', 'attached', 'unattached', 'gp2', 'problems'];
