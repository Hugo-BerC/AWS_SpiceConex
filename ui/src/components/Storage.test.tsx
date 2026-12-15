import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { Storage } from './Storage';
import type { StorageDetailDto } from '../generated/StorageDetailDto';
import type { StorageFsDto } from '../generated/StorageFsDto';
import type { StorageListDto } from '../generated/StorageListDto';
import { ctx } from '../test-utils';

const fs = (over: Partial<StorageFsDto> = {}): StorageFsDto => ({
  service: 'EFS',
  id: 'fs-0efs',
  name: 'shared-data',
  fs_type: 'EFS',
  lifecycle: 'available',
  performance_mode: 'generalPurpose',
  throughput_mode: 'elastic',
  provisioned_mibps: null,
  size_bytes: 52428800,
  storage_capacity_gib: null,
  storage_type: null,
  throughput_capacity_mibps: null,
  deployment_type: null,
  dns_name: 'fs-0efs.efs.example.test',
  vpc_id: null,
  subnet_ids: [],
  encrypted: true,
  created: '2026-03-01T09:30:00Z',
  tags: ['env=dev'],
  props: [],
  ...over,
});

const ontap = fs({
  service: 'FSx',
  id: 'fs-0ontap',
  name: 'netapp',
  fs_type: 'ONTAP',
  storage_capacity_gib: 1024,
  throughput_capacity_mibps: 128,
  performance_mode: null,
  throughput_mode: null,
  props: ['Management endpoint: mgmt.example.test'],
});

const listing = (over: Partial<StorageListDto> = {}): StorageListDto => ({
  items: [fs(), ontap],
  efs_denied: null,
  fsx_denied: null,
  ...over,
});

const detail = (over: Partial<StorageDetailDto> = {}): StorageDetailDto => ({
  children: [
    {
      kind: 'Mount target',
      id: 'fsmt-1',
      name: null,
      status: 'available',
      details: ['Subnet: subnet-1', 'IP address: 10.0.0.5'],
    },
  ],
  denied: [],
  ...over,
});

function setup(
  data: StorageListDto = listing(),
  d: StorageDetailDto = detail(),
  service: 'EFS' | 'FSx' = 'FSx',
) {
  const onList = vi.fn().mockResolvedValue(data);
  const onDetail = vi.fn().mockResolvedValue(d);
  render(<Storage context={ctx()} onList={onList} onDetail={onDetail} service={service} />);
  return { onList, onDetail };
}

describe('Storage', () => {
  it('the EFS page lists EFS only and filters by type and search', async () => {
    setup(listing(), detail(), 'EFS');
    expect(await screen.findByRole('button', { name: 'fs-0efs' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'fs-0ontap' })).toBeNull();
    expect(screen.getByRole('heading', { name: 'EFS' })).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Search'), 'netapp');
    expect(screen.queryByRole('button', { name: 'fs-0efs' })).toBeNull();
  });
  it('the FSx page lists FSx only', async () => {
    setup();
    expect(await screen.findByRole('button', { name: 'fs-0ontap' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'fs-0efs' })).toBeNull();
    await userEvent.selectOptions(screen.getByLabelText('Type'), 'ONTAP');
    expect(screen.getByRole('button', { name: 'fs-0ontap' })).toBeInTheDocument();
  });

  it('shows the detail with type properties and mount targets', async () => {
    const { onDetail } = setup();
    await userEvent.click(await screen.findByRole('button', { name: 'fs-0ontap' }));
    expect(onDetail).toHaveBeenCalledWith('FSx', 'fs-0ontap', 'ONTAP');
    expect(await screen.findByText('mgmt.example.test')).toBeInTheDocument();
    expect(await screen.findByText('fsmt-1')).toBeInTheDocument();
  });

  it('shows a denied list message and keeps the other list', async () => {
    setup(
      listing({ items: [fs()], fsx_denied: 'Access denied: fsx:DescribeFileSystems' }),
      detail(),
      'EFS',
    );
    expect(await screen.findByText(/fsx:DescribeFileSystems/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'fs-0efs' })).toBeInTheDocument();
  });

  it('shows a denied detail call without hiding the rest', async () => {
    setup(listing(), detail({ children: [], denied: ['Access denied: fsx:DescribeVolumes'] }));
    await userEvent.click(await screen.findByRole('button', { name: 'fs-0ontap' }));
    expect(await screen.findByText(/fsx:DescribeVolumes/)).toBeInTheDocument();
    expect(screen.getByText('mgmt.example.test')).toBeInTheDocument();
  });

  it('renders AWS text as text', async () => {
    setup(
      listing({ items: [fs({ id: 'fs-1', name: '<img src=x onerror=alert(1)>' })] }),
      detail(),
      'EFS',
    );
    await waitFor(() =>
      expect(screen.getByText('<img src=x onerror=alert(1)>')).toBeInTheDocument(),
    );
  });
});
