import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { Databases } from './Databases';
import type { DatabaseDto } from '../generated/DatabaseDto';
import type { DatabasesDto } from '../generated/DatabasesDto';
import { ctx } from '../test-utils';

const db = (over: Partial<DatabaseDto> = {}): DatabaseDto => ({
  kind: 'Instance',
  family: 'Rds',
  identifier: 'orders-pg',
  engine: 'postgres',
  engine_version: '16.3',
  engine_mode: null,
  status: 'available',
  class: 'db.m6g.large',
  multi_az: true,
  storage_type: 'gp3',
  allocated_gib: 200,
  iops: 3000,
  throughput_mibps: 125,
  endpoint: 'orders-pg.example.test',
  reader_endpoint: null,
  port: 5432,
  availability_zone: 'eu-west-1a',
  vpc_id: 'vpc-1',
  subnet_group: 'subnets',
  security_groups: ['sg-1'],
  parameter_group: 'default.postgres16',
  backup_retention_days: 7,
  maintenance_window: 'sun:03:00-sun:04:00',
  deletion_protection: true,
  encrypted: true,
  publicly_accessible: false,
  tags: ['env=dev'],
  members: [],
  ...over,
});
const cluster = db({
  kind: 'Cluster',
  family: 'Aurora',
  identifier: 'aurora-demo',
  engine: 'aurora-postgresql',
  class: null,
  endpoint: 'writer.example.test',
  reader_endpoint: 'reader.example.test',
  publicly_accessible: null,
  members: [
    {
      identifier: 'aurora-demo-1',
      role: 'Writer',
      class: 'db.r6g.large',
      status: 'available',
      endpoint: null,
      port: 5432,
    },
    {
      identifier: 'aurora-demo-2',
      role: 'Reader',
      class: 'db.r6g.large',
      status: 'available',
      endpoint: null,
      port: 5432,
    },
  ],
});
const listing = (over: Partial<DatabasesDto> = {}): DatabasesDto => ({
  items: [db(), cluster],
  instances_denied: null,
  clusters_denied: null,
  ...over,
});

function setup(data: DatabasesDto = listing(), family: 'Rds' | 'Aurora' = 'Aurora') {
  const onList = vi.fn().mockResolvedValue(data);
  const onTunnel = vi.fn();
  render(<Databases family={family} context={ctx()} onList={onList} onTunnel={onTunnel} />);
  return { onList, onTunnel };
}

describe('Databases', () => {
  it('the RDS page lists only non-Aurora engines and filters by search', async () => {
    setup(listing(), 'Rds');
    expect(await screen.findByRole('button', { name: 'orders-pg' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'aurora-demo' })).toBeNull();
    await userEvent.type(screen.getByLabelText('Search'), 'nothing-matches');
    expect(screen.queryByRole('button', { name: 'orders-pg' })).toBeNull();
  });
  it('the Aurora page lists only Aurora clusters', async () => {
    setup(listing(), 'Aurora');
    expect(await screen.findByRole('button', { name: 'aurora-demo' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'orders-pg' })).toBeNull();
  });

  it('shows the detail with members and prefills a tunnel to the reader endpoint', async () => {
    const { onTunnel } = setup();
    await userEvent.click(await screen.findByRole('button', { name: 'aurora-demo' }));
    expect(screen.getByText('Writer')).toBeInTheDocument();
    expect(screen.getByText('Reader')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Tunnel to reader endpoint' }));
    expect(onTunnel).toHaveBeenCalledWith({ host: 'reader.example.test', port: 5432 });
  });

  it('shows a denied list message and keeps the other list', async () => {
    setup(
      listing({ items: [cluster], instances_denied: 'Access denied: rds:DescribeDBInstances' }),
    );
    expect(await screen.findByText(/rds:DescribeDBInstances/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'aurora-demo' })).toBeInTheDocument();
  });

  it('renders AWS text as text', async () => {
    setup(listing({ items: [db({ identifier: '<img src=x onerror=alert(1)>' })] }), 'Rds');
    await waitFor(() =>
      expect(screen.getByText('<img src=x onerror=alert(1)>')).toBeInTheDocument(),
    );
  });
});
