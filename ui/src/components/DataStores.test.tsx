// DynamoDB and S3 pages: list, detail with the configuration reads, Metrics tab, denied lists.
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { BucketDetailDto } from '../generated/BucketDetailDto';
import type { DynamoTableDto } from '../generated/DynamoTableDto';
import { ctx } from '../test-utils';
import { DynamoDb, S3 } from './DataStores';

const table = (over: Partial<DynamoTableDto> = {}): DynamoTableDto => ({
  name: 'orders',
  arn: 'arn:aws:dynamodb:us-east-1:123456789012:table/orders',
  status: 'ACTIVE',
  item_count: 12,
  size_bytes: 2048,
  billing_mode: 'PROVISIONED',
  read_capacity: 5,
  write_capacity: 2,
  table_class: 'STANDARD',
  keys: 'pk (HASH)',
  gsis: [{ name: 'gsi1', keys: 's (HASH)', status: 'ACTIVE' }],
  lsis: [],
  stream: null,
  encryption: 'AWS owned key',
  deletion_protection: false,
  replicas: [],
  created: null,
  problems: ['Deletion protection is off'],
  ...over,
});

describe('DynamoDB page', () => {
  it('lists tables with billing and opens the detail with TTL and PITR', async () => {
    const onList = vi.fn().mockResolvedValue({
      items: [table(), table({ name: '<b>x</b>', billing_mode: 'PAY_PER_REQUEST', problems: [] })],
      undescribed: [],
      denied: null,
    });
    const onDetail = vi.fn().mockResolvedValue({
      table: table(),
      ttl: 'ENABLED (attribute exp)',
      pitr: 'DISABLED',
      tags: ['team=a'],
      notes: ['Tags: access denied'],
    });
    render(<DynamoDb context={ctx()} onList={onList} onDetail={onDetail} />);
    expect(await screen.findByText('Provisioned (RCU 5, WCU 2)')).toBeInTheDocument();
    expect(screen.getByText('On-demand')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '<b>x</b>' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'orders' }));
    expect(await screen.findByText('ENABLED (attribute exp)')).toBeInTheDocument();
    expect(onDetail).toHaveBeenCalledWith('orders');
    expect(screen.getByText('gsi1: s (HASH) (ACTIVE)')).toBeInTheDocument();
    expect(screen.getByText('Tags: access denied')).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: 'Metrics' })).toBeInTheDocument();
  });

  it('shows a denied list as a message', async () => {
    const onList = vi.fn().mockResolvedValue({
      items: [],
      undescribed: [],
      denied: 'Access denied: this identity cannot call dynamodb:ListTables',
    });
    render(<DynamoDb context={ctx()} onList={onList} onDetail={vi.fn()} />);
    expect(await screen.findByRole('alert')).toHaveTextContent('dynamodb:ListTables');
  });
});

const detail = (over: Partial<BucketDetailDto> = {}): BucketDetailDto => ({
  name: 'site-example',
  region: 'eu-west-1',
  versioning: 'Never enabled',
  mfa_delete: null,
  encryption: 'AES256',
  public_access_block: [],
  policy_public: true,
  object_lock: null,
  lifecycle_rules: null,
  replication: null,
  logging: null,
  tags: [],
  notes: [],
  problems: ['The bucket policy makes the bucket public'],
  ...over,
});

describe('S3 page', () => {
  it('lists buckets and reads the configuration in the bucket region', async () => {
    const onList = vi.fn().mockResolvedValue({
      items: [{ name: 'site-example', region: null, created: null }],
      denied: null,
    });
    const onDetail = vi.fn().mockResolvedValue(detail());
    render(<S3 context={ctx()} onList={onList} onDetail={onDetail} />);
    expect(await screen.findByText('Read on open')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'site-example' }));
    expect(onDetail).toHaveBeenCalledWith('site-example', null);
    expect(
      await screen.findByText('The bucket policy makes the bucket public'),
    ).toBeInTheDocument();
    expect(screen.getAllByText('Not configured').length).toBeGreaterThan(2);
    expect(screen.getByText('eu-west-1')).toBeInTheDocument();
  });
});
