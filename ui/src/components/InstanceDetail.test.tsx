import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { InstanceDetailDto } from '../generated/InstanceDetailDto';
import type { RecommendationsDto } from '../generated/RecommendationsDto';
import { ctx, node } from '../test-utils';
import { InstanceDetail, type InstanceDetailApi } from './InstanceDetail';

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
const rec = (over: Partial<RecommendationsDto> = {}): RecommendationsDto => ({
  instance: {
    finding: 'Overprovisioned',
    reasons: ['CPUOverprovisioned'],
    current_type: 'm5.large',
    utilization: ['CPU MAXIMUM 12.0%'],
    lookback_days: 14,
    last_refresh: '2026-12-10T03:00:00Z',
    options: [
      {
        rank: 1,
        instance_type: 'm5.medium',
        performance_risk: 1,
        projected: ['CPU MAXIMUM 24.0%'],
        savings_percent: 50,
        savings_monthly: 34.56,
        savings_currency: 'USD',
      },
    ],
  },
  instance_note: null,
  volumes: [],
  volumes_note: null,
  opt_in_required: false,
  ...over,
});

function setup(answers: Record<string, InstanceDetailDto>, recs: RecommendationsDto = rec()) {
  const api: InstanceDetailApi = {
    detail: vi.fn((_id: string, section: string) => Promise.resolve(answers[section] ?? empty({}))),
    recommendations: vi.fn().mockResolvedValue(recs),
    previewDashboard: vi.fn().mockResolvedValue({
      name: `SpiceConex-${ID}`,
      console_url: 'https://example.test/dash',
      widgets: ['vol-0123456789abcdef0 (/dev/xvda) IOPS'],
    }),
    listVolumes: vi.fn().mockResolvedValue([]),
    volumeSizing: vi.fn().mockResolvedValue({
      items: [
        {
          volume_id: 'vol-0123456789abcdef0',
          volume_type: 'gp2',
          size_gib: 100,
          current_iops: 300,
          current_mibps: 128,
          samples: 4000,
          iops_p99: 900,
          iops_max: 1500,
          mibps_p99: 30.5,
          mibps_max: 60,
          queue_p99: null,
          burst_balance_min: 40,
          action: 'migrate',
          target_type: 'gp3',
          target_iops: 3000,
          target_mibps: 125,
          note: 'Estimate from 5-minute averages.',
        },
      ],
      lookback_days: 14,
      denied: null,
    }),
    createDashboard: vi.fn(),
    deleteDashboard: vi.fn(),
  };
  render(<InstanceDetail node={node(ID, { name: 'web-01' })} context={ctx()} api={api} />);
  return api;
}

describe('InstanceDetail', () => {
  it('loads the summary first and each other section only when opened', async () => {
    const api = setup({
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
          tags: [{ key: 'Env', value: '<b>dev</b>' }],
        },
      }),
      ami: empty({
        ami: {
          image_id: 'ami-1',
          name: 'old-image',
          description: null,
          owner_id: null,
          owner_alias: 'amazon',
          created: null,
          platform: null,
          architecture: null,
          state: 'available',
          deprecation_time: '2020-01-01T00:00:00Z',
          deprecated: true,
          deregistered: false,
          public: true,
        },
      }),
    });
    expect(await screen.findByText('m5.large')).toBeInTheDocument();
    expect(screen.getByText(/1 tags\. See the Tags tab/)).toBeInTheDocument();
    expect(api.detail).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole('tab', { name: 'AMI' }));
    expect(await screen.findByText(/Deprecated: this AMI/)).toBeInTheDocument();
    expect(api.detail).toHaveBeenCalledWith(ID, 'ami');
    expect(api.detail).toHaveBeenCalledTimes(2);
    // The Tags tab is a searchable table. Values are text, never markup.
    await userEvent.click(screen.getByRole('tab', { name: 'Tags' }));
    const tags = await screen.findByRole('table', { name: 'Tags' });
    expect(within(tags).getByText('Env')).toBeInTheDocument();
    expect(within(tags).getByText('<b>dev</b>')).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Search tags'), 'nothing');
    expect(within(tags).getByText('No tag matches.')).toBeInTheDocument();
  });

  it('shows a deregistered AMI and a refused section as messages', async () => {
    setup({
      ami: empty({
        ami: {
          image_id: 'ami-gone',
          name: null,
          description: null,
          owner_id: null,
          owner_alias: null,
          created: null,
          platform: null,
          architecture: null,
          state: null,
          deprecation_time: null,
          deprecated: false,
          deregistered: true,
          public: false,
        },
      }),
      storage: empty({ denied: 'Access denied: this identity cannot call ec2:DescribeInstances' }),
    });
    await userEvent.click(screen.getByRole('tab', { name: 'AMI' }));
    expect(await screen.findByText(/deregistered or not visible/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('tab', { name: 'Storage' }));
    expect(await screen.findByText(/cannot call ec2:DescribeInstances/)).toBeInTheDocument();
  });

  it('lists the volumes, security rules and network interfaces', async () => {
    setup({
      storage: empty({
        storage: {
          root_device: '/dev/xvda',
          instance_store: [],
          volumes: [
            ...['0', '1', '2'].map((n) => ({
              id: `vol-${n}`,
              device: `/dev/sd${n}`,
              size_gib: 30,
              volume_type: 'gp3',
              iops: 3000,
              throughput_mibps: 125,
              encrypted: n !== '2',
              kms_key_id: null,
              delete_on_termination: n === '0',
              state: 'in-use',
            })),
          ],
        },
      }),
      security: empty({
        security: {
          groups: [
            {
              id: 'sg-1',
              name: 'web',
              description: null,
              inbound: [
                {
                  protocol: 'TCP',
                  ports: '443',
                  sources: ['0.0.0.0/0'],
                  description: null,
                  open_to_world: true,
                },
              ],
              outbound: [],
            },
          ],
          group_ids: [],
          instance_profile_arn: 'arn:aws:iam::123456789012:instance-profile/web',
          instance_profile_name: 'web',
          key_name: 'k',
          imds_tokens: 'required',
          imds_hop_limit: 1,
          imds_endpoint: 'enabled',
          encryption: '2 of 3 EBS volumes are encrypted',
        },
      }),
      network: empty({
        network: {
          vpc_id: 'vpc-1',
          subnet_id: 'subnet-1',
          subnet_cidr: '10.0.1.0/24',
          private_ip: '10.0.1.5',
          private_dns: null,
          public_ip: null,
          public_dns: null,
          source_dest_check: true,
          elastic_ips: [],
          enis: [
            {
              id: 'eni-1',
              description: null,
              subnet_id: 'subnet-1',
              private_ips: ['10.0.1.5'],
              public_ip: null,
              security_groups: ['sg-1'],
              device_index: 0,
              status: 'in-use',
            },
          ],
        },
      }),
    });
    await userEvent.click(screen.getByRole('tab', { name: 'Storage' }));
    expect(await screen.findByText('vol-2')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('tab', { name: 'Security' }));
    expect(await screen.findByText(/open to the internet/)).toBeInTheDocument();
    expect(screen.getByText('2 of 3 EBS volumes are encrypted')).toBeInTheDocument();
    expect(screen.getByText(/IMDSv2 only/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('tab', { name: 'Network' }));
    expect(await screen.findByText('10.0.1.0/24')).toBeInTheDocument();
    expect(screen.getByText('eni-1')).toBeInTheDocument();
  });

  it('performance shows the dashboard preview and the recommendation options', async () => {
    setup({});
    await userEvent.click(screen.getByRole('tab', { name: 'Performance' }));
    expect(await screen.findByText('Dashboard preview: SpiceConex-' + ID)).toBeInTheDocument();
    expect(screen.getByText('vol-0123456789abcdef0 (/dev/xvda) IOPS')).toBeInTheDocument();
    expect(await screen.findByText('Overprovisioned')).toBeInTheDocument();
    expect(screen.getByText('m5.medium')).toBeInTheDocument();
    expect(screen.getByText('34.56 USD')).toBeInTheDocument();
  });

  it('has no duplicate dashboard button in the header and shows the sizing advice in Performance', async () => {
    const api = setup({});
    expect(screen.queryByRole('button', { name: 'EBS performance dashboard' })).toBeNull();
    await userEvent.click(screen.getByRole('tab', { name: 'Performance' }));
    expect(await screen.findByText('Dashboard preview: SpiceConex-' + ID)).toBeInTheDocument();
    expect(
      await screen.findByText('Migrate gp2 to gp3 with 3,000 IOPS and 125 MiB/s'),
    ).toBeInTheDocument();
    expect(screen.getByText('Estimate')).toBeInTheDocument();
    expect(api.volumeSizing).toHaveBeenCalledWith(ID);
    expect(
      screen.getByRole('button', { name: 'Create performance dashboard' }),
    ).toBeInTheDocument();
    expect(api.listVolumes).toHaveBeenCalledWith(ID);
  });
  it('performance explains a missing opt-in', async () => {
    setup(
      {},
      rec({
        instance: null,
        instance_note: 'Compute Optimizer is not enabled for this account.',
        opt_in_required: true,
      }),
    );
    await userEvent.click(screen.getByRole('tab', { name: 'Performance' }));
    expect(await screen.findByText(/not enabled for this account/)).toBeInTheDocument();
  });
});
describe('instance metrics tab', () => {
  it('asks for the EC2 metrics of this instance in the context region', async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    vi.mocked(invoke).mockReset();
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
    setup({});
    await userEvent.click(screen.getByRole('tab', { name: 'Metrics' }));
    expect(await screen.findByText(/has no data for this resource/)).toBeInTheDocument();
    expect(vi.mocked(invoke)).toHaveBeenCalledWith('get_metrics', {
      request: { kind: 'ec2', id: ID, id2: null, region: ctx().region, range: '6h' },
    });
  });
});
