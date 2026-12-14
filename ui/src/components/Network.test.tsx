import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { Network } from './Network';
import type { DnsRegionalDto } from '../generated/DnsRegionalDto';
import type { DnsZoneDetailDto } from '../generated/DnsZoneDetailDto';
import type { DnsZoneListDto } from '../generated/DnsZoneListDto';
import { ctx } from '../test-utils';

const zones: DnsZoneListDto = {
  items: [
    {
      id: 'ZPRIV',
      name: 'corp.example.test.',
      private: true,
      record_count: 3,
      comment: 'Internal',
      linked_service: null,
    },
    {
      id: 'ZPUB',
      name: 'example.test.',
      private: false,
      record_count: 2,
      comment: null,
      linked_service: null,
    },
  ],
  denied: null,
};
const rec = (name: string, rtype: string, over = {}) => ({
  name,
  rtype,
  ttl: 60,
  values: ['10.0.0.1'],
  alias_target: null,
  routing: null,
  set_identifier: null,
  ...over,
});
const detail: DnsZoneDetailDto = {
  vpcs: ['vpc-1 (eu-west-1)'],
  records: [
    rec('web.corp.example.test.', 'A', { routing: 'Weighted: 70', set_identifier: 'blue' }),
    rec('app.corp.example.test.', 'A', { values: [], alias_target: 'alb.example.test. (ZALB)' }),
    rec('corp.example.test.', 'TXT', { values: ['"v=spf1 -all"'] }),
  ],
  denied: [],
};
const regional: DnsRegionalDto = {
  profiles: [
    {
      id: 'rp-1',
      name: 'shared-dns',
      status: 'COMPLETE',
      share_status: null,
      owner_id: null,
      vpcs: ['vpc-1'],
      resources: ['Private hosted zone: corp (arn)'],
    },
  ],
  profiles_note: null,
  rules: [
    {
      id: 'rslvr-rr-1',
      name: 'forward-corp',
      domain: 'onprem.example.test.',
      rule_type: 'FORWARD',
      targets: ['192.0.2.10:53'],
      endpoint_id: 'rslvr-out-1',
      owner_id: null,
      share_status: null,
      vpcs: [],
    },
  ],
  rules_note: null,
  endpoints: [],
  endpoints_note: 'Access denied: this identity cannot call route53resolver:ListResolverEndpoints',
};

function setup(over: Partial<Parameters<typeof Network>[0]> = {}) {
  const props = {
    context: ctx(),
    onZones: vi.fn().mockResolvedValue(zones),
    onZoneDetail: vi.fn().mockResolvedValue(detail),
    onRegional: vi.fn().mockResolvedValue(regional),
    ...over,
  };
  render(<Network {...props} />);
  return props;
}

describe('Network', () => {
  it('asks for a context first', () => {
    setup({ context: null });
    expect(screen.getByText('Select a profile and region first.')).toBeInTheDocument();
  });

  it('lists private zones by default, can show public, and says Route 53 is global', async () => {
    setup();
    expect(await screen.findByRole('button', { name: 'corp.example.test.' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'example.test.' })).toBeNull();
    expect(screen.getByText(/global service/)).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText('Zone type'), 'public');
    expect(await screen.findByRole('button', { name: 'example.test.' })).toBeInTheDocument();
  });

  it('shows VPCs and records of a zone and filters them by type', async () => {
    const p = setup();
    await userEvent.click(await screen.findByRole('button', { name: 'corp.example.test.' }));
    expect(await screen.findByText('Weighted: 70')).toBeInTheDocument();
    expect(p.onZoneDetail).toHaveBeenCalledWith('ZPRIV', true);
    expect(screen.getByText('vpc-1 (eu-west-1)')).toBeInTheDocument();
    expect(screen.getByText('alb.example.test. (ZALB)')).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText('Record type'), 'TXT');
    expect(screen.queryByText('Weighted: 70')).toBeNull();
    expect(screen.getByText('"v=spf1 -all"')).toBeInTheDocument();
  });

  it('shows a denied zone list as a message', async () => {
    setup({
      onZones: vi
        .fn()
        .mockResolvedValue({ items: [], denied: 'Access denied: route53:ListHostedZones' }),
    });
    expect(await screen.findByRole('alert')).toHaveTextContent('route53:ListHostedZones');
  });

  it('shows profiles, rules and a per-list message for endpoints', async () => {
    const p = setup();
    await userEvent.click(screen.getByRole('button', { name: 'Profiles and Resolver' }));
    await waitFor(() => expect(p.onRegional).toHaveBeenCalled());
    expect(await screen.findByText('shared-dns')).toBeInTheDocument();
    expect(screen.getByText('192.0.2.10:53')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('ListResolverEndpoints');
  });
});
