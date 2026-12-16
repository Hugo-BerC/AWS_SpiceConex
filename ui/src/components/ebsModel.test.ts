import { describe, expect, it } from 'vitest';
import type { EbsVolumeDto } from '../generated/EbsVolumeDto';
import { dashboardName, MAX_DASHBOARD_VOLUMES, planDashboards, planProblem } from './ebsModel';
const v = (n: number, instances: string[]): EbsVolumeDto => ({
  id: `vol-${n.toString(16).padStart(17, '0')}`,
  name: null,
  volume_type: 'gp3',
  size_gib: 8,
  iops: null,
  throughput_mibps: null,
  state: 'in-use',
  availability_zone: 'a',
  encrypted: true,
  device: null,
  instance_ids: instances,
  created: null,
  problems: [],
});
describe('dashboard plans', () => {
  it('names a dashboard after the instance, the filter or the selection with a part number', () => {
    expect(dashboardName('attached', 2)).toBe('SpiceConex-EBS-attached-2');
    const one = planDashboards([v(2, ['i-a']), v(1, ['i-a'])], 'split', 'attached');
    expect(one.map((i) => i.name)).toEqual(['SpiceConex-EBS-i-a-1']);
    expect(one[0]?.volumeIds).toEqual([v(1, []).id, v(2, []).id]);
    const mixed = planDashboards([v(1, ['i-a']), v(2, ['i-b'])], 'split', 'selection');
    expect(mixed.map((i) => i.name)).toEqual(['SpiceConex-EBS-selection-1']);
  });
  it('splits over 20 volumes into parts and groups per instance, volumes without one under unattached', () => {
    const all = Array.from({ length: 45 }, (_, k) =>
      v(k + 1, ['i-a', 'i-b'].slice(0, 1 + (k % 2))),
    );
    const split = planDashboards(all, 'split', 'attached');
    expect(split.map((i) => [i.name, i.volumeIds.length])).toEqual([
      ['SpiceConex-EBS-attached-1', MAX_DASHBOARD_VOLUMES],
      ['SpiceConex-EBS-attached-2', MAX_DASHBOARD_VOLUMES],
      ['SpiceConex-EBS-attached-3', 5],
    ]);
    const per = planDashboards(
      [v(1, ['i-a']), v(2, ['i-b']), v(3, []), v(4, ['i-a'])],
      'per-instance',
      'x',
    );
    expect(per.map((i) => [i.label, i.volumeIds.length])).toEqual([
      ['i-a', 2],
      ['i-b', 1],
      ['unattached', 1],
    ]);
  });
  it('refuses an empty plan and a plan with too many parts', () => {
    expect(planProblem([])).toBe('Select at least one volume');
    const huge = Array.from({ length: 20 * 100 }, (_, k) => v(k + 1, []));
    expect(planProblem(planDashboards(huge, 'split', 'selection'))).toMatch(/at most 99 parts/);
  });
});
