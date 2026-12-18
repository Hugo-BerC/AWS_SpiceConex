// The real Fleet with a row clicked: the details drawer opens with every tab, each tab loads when
// it is opened, and the drawer has a layout that cannot hide it (resizable, closable).
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { describe, expect, it, vi } from 'vitest';
import type { InstanceDetailDto } from '../generated/InstanceDetailDto';
import { ctx, fleet, node } from '../test-utils';
import { Fleet } from './Fleet';
import type { InstanceDetailApi } from './InstanceDetail';
const ID = 'i-0123456789abcdef0';
const empty = (over: Partial<InstanceDetailDto>): InstanceDetailDto => ({
  not_found: false,
  denied: null,
  notes: [],
  summary: null,
  ami: null,
  storage: null,
  security: null,
  network: null,
  monitoring: null,
  ...over,
});
const answers: Record<string, InstanceDetailDto> = {
  summary: empty({
    summary: {
      id: ID,
      name: 'web-01',
      state: 'running',
      instance_type: 'm5.large',
      platform: 'Linux/UNIX',
      architecture: 'x86_64',
      launch_time: null,
      availability_zone: 'eu-west-1a',
      tenancy: 'default',
      image_id: 'ami-1',
      ebs_optimized: true,
      tags: [
        { key: 'Env', value: 'dev' },
        { key: 'Owner', value: 'a very long value '.repeat(8) },
      ],
    },
  }),
  ami: empty({ denied: 'Access denied: this identity cannot call ec2:DescribeImages' }),
  storage: empty({ storage: { root_device: '/dev/xvda', volumes: [], instance_store: [] } }),
  security: empty({
    security: {
      instance_profile_name: 'web-profile',
      instance_profile_arn: 'arn:aws:iam::123456789012:instance-profile/web-profile',
      key_name: null,
      imds_tokens: 'required',
      imds_hop_limit: 1,
      imds_endpoint: 'enabled',
      encryption: null,
      group_ids: [],
      groups: [],
    },
  }),
  network: empty({
    network: {
      vpc_id: 'vpc-1',
      subnet_id: 'subnet-1',
      subnet_cidr: '10.0.0.0/24',
      private_ip: '10.0.0.5',
      private_dns: null,
      public_ip: null,
      public_dns: null,
      elastic_ips: [],
      source_dest_check: true,
      enis: [],
    },
  }),
  monitoring: empty({ monitoring: { detailed: 'enabled', checks: null } }),
};
function setup() {
  const api: InstanceDetailApi = {
    detail: vi.fn((_id: string, section: string) => Promise.resolve(answers[section] ?? empty({}))),
    recommendations: vi.fn().mockResolvedValue({
      instance: null,
      instance_note: 'Compute Optimizer has no recommendation for this instance.',
      volumes: [],
      volumes_note: null,
      opt_in_required: false,
    }),
    previewDashboard: vi.fn().mockResolvedValue({
      name: 'SpiceConex-x',
      console_url: 'https://example.test/d',
      widgets: [],
    }),
    listVolumes: vi.fn().mockResolvedValue([]),
    volumeSizing: vi.fn().mockResolvedValue({ items: [], lookback_days: 14, denied: null }),
    createDashboard: vi.fn(),
    deleteDashboard: vi.fn(),
  };
  const rows = [
    node(ID, { name: 'web-01', tags: { Name: 'web-01', Env: 'dev' } }),
    node('mi-0123456789abcdef0', { kind: 'Hybrid', name: 'onprem', tags: { Site: 'dc1' } }),
  ];
  render(
    <Fleet
      fleet={fleet(1, rows)}
      selection={[]}
      blockedReason={null}
      onSelect={vi.fn()}
      onDiagnose={vi.fn()}
      onLoad={vi.fn()}
      onOpenSessions={vi.fn()}
      context={ctx()}
      detailApi={api}
    />,
  );
  return api;
}
describe('Fleet details drawer', () => {
  it('opens on a plain row click, whatever the checkboxes say, with every tab', async () => {
    vi.mocked(invoke).mockResolvedValue({
      range: '6h',
      region: 'us-east-1',
      period_seconds: 300,
      start: 0,
      end: 1,
      console_url: 'https://example.invalid/',
      charts: [],
      denied: null,
      no_data: true,
    });
    const api = setup();
    expect(screen.queryByRole('complementary', { name: 'Node details' })).not.toBeInTheDocument();
    await userEvent.click(screen.getByText('web-01', { selector: 'td' }));
    const drawer = screen.getByRole('complementary', { name: 'Node details' });
    const tabs = within(drawer)
      .getAllByRole('tab')
      .map((t) => t.textContent);
    expect(tabs).toEqual([
      'Summary',
      'AMI',
      'Storage',
      'Security',
      'Network',
      'Monitoring',
      'Metrics',
      'Performance',
      'Tags',
    ]);
    expect(await within(drawer).findByText('m5.large')).toBeInTheDocument();
    expect(api.detail).toHaveBeenCalledWith(ID, 'summary');
    // Each tab loads when opened and renders its own content or its refusal.
    const expected: [string, string | RegExp][] = [
      ['AMI', /cannot call ec2:DescribeImages/],
      ['Storage', '/dev/xvda'],
      ['Security', 'web-profile'],
      ['Network', '10.0.0.5'],
      ['Monitoring', 'On'],
      ['Performance', /no recommendation for this instance/],
    ];
    for (const [tab, text] of expected) {
      await userEvent.click(within(drawer).getByRole('tab', { name: tab }));
      expect((await within(drawer).findAllByText(text)).length).toBeGreaterThan(0);
    }
    expect(api.detail).toHaveBeenCalledWith(ID, 'ami');
    expect(api.detail).toHaveBeenCalledWith(ID, 'monitoring');
    await userEvent.click(within(drawer).getByRole('tab', { name: 'Metrics' }));
    expect(within(drawer).getByRole('region', { name: 'Metrics' })).toBeInTheDocument();
    // Tags: a searchable, wrapped key and value table.
    await userEvent.click(within(drawer).getByRole('tab', { name: 'Tags' }));
    const table = await within(drawer).findByRole('table', { name: 'Tags' });
    expect(within(table).getByText('Env')).toBeInTheDocument();
    await userEvent.type(within(drawer).getByLabelText('Search tags'), 'owner');
    expect(within(table).queryByText('Env')).not.toBeInTheDocument();
    expect(within(drawer).getByText('1 of 2 tags')).toBeInTheDocument();
  });
  it('shows the basics of a node without an EC2 record, and closes', async () => {
    setup();
    await userEvent.click(screen.getByText('onprem', { selector: 'td' }));
    const drawer = screen.getByRole('complementary', { name: 'Node details' });
    expect(within(drawer).queryByRole('tab')).not.toBeInTheDocument();
    expect(within(drawer).getByText('mi-0123456789abcdef0')).toBeInTheDocument();
    expect(within(drawer).getByText('Site')).toBeInTheDocument();
    await userEvent.click(within(drawer).getByRole('button', { name: 'Close details' }));
    expect(screen.queryByRole('complementary', { name: 'Node details' })).not.toBeInTheDocument();
  });
  it('resizes with the keyboard and remembers the width', async () => {
    setup();
    window.localStorage.removeItem('spiceconex.fleet.drawer');
    await userEvent.click(screen.getByText('web-01', { selector: 'td' }));
    const handle = screen.getByRole('separator', { name: 'Resize the details panel' });
    const before = Number(handle.getAttribute('aria-valuenow'));
    handle.focus();
    await userEvent.keyboard('{ArrowLeft}');
    expect(Number(handle.getAttribute('aria-valuenow'))).toBe(before + 32);
    expect(window.localStorage.getItem('spiceconex.fleet.drawer')).toBe(String(before + 32));
  });
});
