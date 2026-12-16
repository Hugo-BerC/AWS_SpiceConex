import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { Containers } from './Containers';
import type { EcsClusterListDto } from '../generated/EcsClusterListDto';
import type { EcsServiceDto } from '../generated/EcsServiceDto';
import type { EcsTaskListDto } from '../generated/EcsTaskListDto';
import type { EksClusterListDto } from '../generated/EksClusterListDto';
import type { EksDetailDto } from '../generated/EksDetailDto';
import { ctx } from '../test-utils';

const clusters: EcsClusterListDto = {
  items: [
    {
      name: 'prod-apps',
      status: 'ACTIVE',
      active_services: 2,
      running_tasks: 4,
      pending_tasks: 0,
      container_instances: 0,
      capacity_providers: ['FARGATE'],
      container_insights: 'enabled',
      tags: ['env=prod'],
    },
  ],
  denied: null,
};

const svc = (name: string, over: Partial<EcsServiceDto> = {}): EcsServiceDto => ({
  name,
  status: 'ACTIVE',
  launch: 'FARGATE',
  desired: 3,
  running: 3,
  pending: 0,
  task_definition: `${name}:7`,
  deployments: [
    {
      id: 'ecs-svc/1',
      status: 'PRIMARY',
      rollout_state: 'COMPLETED',
      rollout_reason: null,
      desired: 3,
      running: 3,
      pending: 0,
      failed_tasks: 0,
      task_definition: `${name}:7`,
    },
  ],
  load_balancers: [],
  subnets: ['subnet-1'],
  security_groups: ['sg-1'],
  public_ip: 'DISABLED',
  events: ['(service) has reached a steady state.'],
  problems: [],
  ...over,
});

const services = {
  items: [
    svc('web'),
    svc('payments', {
      running: 1,
      problems: ['Running 1 below desired 3', 'Deployment ecs-svc/2 failed'],
    }),
  ],
  denied: null,
};

const task = (id: string, last: string, health: string) => ({
  id,
  last_status: last,
  desired_status: last === 'STOPPED' ? 'STOPPED' : 'RUNNING',
  health,
  containers: [{ name: 'app', status: last, health, exit_code: last === 'STOPPED' ? 1 : null }],
  stopped_reason: last === 'STOPPED' ? 'Essential container exited' : null,
  started_at: null,
  stopped_at: null,
  availability_zone: 'eu-west-1a',
  private_ip: '10.0.1.25',
  task_definition: 'app:7',
});
const tasks: EcsTaskListDto = {
  items: [
    task('t-ok', 'RUNNING', 'HEALTHY'),
    task('t-bad', 'RUNNING', 'UNHEALTHY'),
    task('t-old', 'STOPPED', 'UNKNOWN'),
  ],
  summary: { healthy: 1, unhealthy: 1, unknown: 0, pending: 0, stopped_recently: 1 },
  problems: ['1 unhealthy task(s)'],
  denied: null,
};

const eksClusters: EksClusterListDto = {
  items: [
    {
      name: 'platform',
      status: 'ACTIVE',
      version: '1.31',
      platform_version: 'eks.12',
      endpoint: 'https://example.test',
      public_access: false,
      private_access: true,
      vpc_id: 'vpc-1',
      subnets: ['subnet-1'],
      security_groups: ['sg-1'],
      logging: ['api'],
      tags: [],
      health_issues: [],
    },
  ],
  denied: null,
};
const eksDetail: EksDetailDto = {
  nodegroups: [
    {
      name: 'general',
      status: 'ACTIVE',
      instance_types: ['m6i.large'],
      capacity_type: 'ON_DEMAND',
      desired: 3,
      min: 2,
      max: 6,
      ami_type: 'AL2023_x86_64_STANDARD',
      release_version: '1.31.2',
      health_issues: [],
    },
  ],
  nodegroups_note: null,
  fargate: [],
  fargate_note: 'Access denied: this identity cannot call eks:DescribeFargateProfile',
  addons: [
    {
      name: 'coredns',
      version: 'v1.11.3',
      status: 'DEGRADED',
      health_issues: ['InsufficientNumberOfReplicas: replicas are not ready'],
    },
  ],
  addons_note: null,
};

function setup(over: Partial<Parameters<typeof Containers>[0]> = {}, part: 'ecs' | 'eks' = 'ecs') {
  const props = {
    context: ctx(),
    onEcsClusters: vi.fn().mockResolvedValue(clusters),
    onEcsServices: vi.fn().mockResolvedValue(services),
    onEcsTasks: vi.fn().mockResolvedValue(tasks),
    onEksClusters: vi.fn().mockResolvedValue(eksClusters),
    onEksDetail: vi.fn().mockResolvedValue(eksDetail),
    ...over,
  };
  render(<Containers {...props} part={part} />);
  return props;
}

describe('Containers', () => {
  it('asks for a context first', () => {
    setup({ context: null });
    expect(screen.getByText('Select a profile and region first.')).toBeInTheDocument();
  });

  it('lists ECS services of a cluster, highlights problems and filters to them', async () => {
    const p = setup();
    await userEvent.click(await screen.findByRole('button', { name: 'prod-apps' }));
    expect(p.onEcsServices).toHaveBeenCalledWith('prod-apps');
    expect(await screen.findByRole('button', { name: 'payments' })).toBeInTheDocument();
    expect(screen.getByText(/Problem: Running 1 below desired 3/)).toBeInTheDocument();
    await userEvent.click(screen.getByLabelText('Problems only'));
    expect(screen.queryByRole('button', { name: 'web' })).toBeNull();
    expect(screen.getByRole('button', { name: 'payments' })).toBeInTheDocument();
  });

  it('shows task health badges, deployments, events and stopped task details', async () => {
    const p = setup();
    await userEvent.click(await screen.findByRole('button', { name: 'prod-apps' }));
    await userEvent.click(await screen.findByRole('button', { name: 'payments' }));
    expect(p.onEcsTasks).toHaveBeenCalledWith('prod-apps', 'payments');
    const summary = await screen.findByLabelText('Task health summary');
    expect(within(summary).getByText('Unhealthy 1')).toBeInTheDocument();
    expect(within(summary).getByText('Stopped recently 1')).toBeInTheDocument();
    expect(screen.getByText('Essential container exited')).toBeInTheDocument();
    expect(screen.getByText('1 unhealthy task(s)')).toBeInTheDocument();
    expect(screen.getByText('(service) has reached a steady state.')).toBeInTheDocument();
  });

  it('shows a denied service list as a message and keeps the clusters', async () => {
    setup({
      onEcsServices: vi.fn().mockResolvedValue({
        items: [],
        denied: 'Access denied: this identity cannot call ecs:ListServices',
      }),
    });
    await userEvent.click(await screen.findByRole('button', { name: 'prod-apps' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('ecs:ListServices');
    await userEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByRole('button', { name: 'prod-apps' })).toBeInTheDocument();
  });

  it('shows EKS node groups and add-ons, and a per-list message for Fargate', async () => {
    const p = setup({}, 'eks');
    await userEvent.click(await screen.findByRole('button', { name: 'platform' }));
    expect(p.onEksDetail).toHaveBeenCalledWith('platform');
    expect(await screen.findByText('general')).toBeInTheDocument();
    expect(
      screen.getByText('InsufficientNumberOfReplicas: replicas are not ready'),
    ).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('DescribeFargateProfile');
    expect(screen.getByText('https://example.test')).toBeInTheDocument();
  });
});
