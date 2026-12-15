import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { CertificateDto } from '../generated/CertificateDto';
import type { DistributionDto } from '../generated/DistributionDto';
import { ctx } from '../test-utils';
import type { EdgeApi } from './EdgePanels';
import { Network } from './Network';

const dist = (over: Partial<DistributionDto> = {}): DistributionDto => ({
  id: 'E1AAA',
  arn: 'arn:aws:cloudfront::123456789012:distribution/E1AAA',
  domain_name: 'd1.cloudfront.net',
  aliases: ['www.example.test'],
  status: 'Deployed',
  enabled: true,
  origins: [{ domain: 'bucket.s3.amazonaws.com', kind: 'S3' }],
  viewer_protocol_policy: 'redirect-to-https',
  price_class: 'PriceClass_100',
  web_acl_id: null,
  certificate: 'CloudFront default certificate',
  http_version: 'http2',
  last_modified: '2026-11-20T10:15:00Z',
  comment: null,
  ...over,
});
const cert = (over: Partial<CertificateDto> = {}): CertificateDto => ({
  arn: 'arn:aws:acm:eu-west-1:123456789012:certificate/aaaa',
  region: 'eu-west-1',
  domain: 'api.example.test',
  sans: ['api.example.test'],
  status: 'ISSUED',
  cert_type: 'Amazon issued',
  key_algorithm: 'RSA-2048',
  in_use_by: [],
  in_use: false,
  issued_at: null,
  not_after: '2027-01-01T00:00:00Z',
  days_left: 200,
  renewal_eligibility: 'ELIGIBLE',
  renewal_status: null,
  failure_reason: null,
  validations: [],
  problem: false,
  validation_problem: false,
  ...over,
});

function setup(over: Partial<EdgeApi> = {}) {
  const edge: EdgeApi = {
    distributions: vi.fn().mockResolvedValue({
      items: [
        dist(),
        dist({ id: 'E2BBB', domain_name: 'd2.cloudfront.net', enabled: false, aliases: [] }),
      ],
      denied: null,
    }),
    certificates: vi.fn().mockResolvedValue({
      items: [
        cert({
          domain: 'soon.example.test',
          arn: 'arn:aws:acm:eu-west-1:1:certificate/b',
          days_left: 10,
          problem: true,
        }),
        cert(),
        cert({
          domain: 'new.example.test',
          arn: 'arn:aws:acm:eu-west-1:1:certificate/c',
          status: 'PENDING_VALIDATION',
          days_left: null,
          not_after: null,
          problem: true,
          validation_problem: true,
        }),
      ],
      notes: [],
    }),
    certificate: vi.fn((_r: string, arn: string) =>
      Promise.resolve(
        cert({
          arn,
          sans: ['api.example.test', 'api2.example.test'],
          in_use_by: ['arn:aws:elasticloadbalancing:eu-west-1:1:loadbalancer/app/x'],
          validations: [{ domain: 'api.example.test', method: 'DNS', status: 'SUCCESS' }],
        }),
      ),
    ),
    ...over,
  };
  render(
    <Network
      context={ctx()}
      onZones={vi.fn().mockResolvedValue({ items: [], denied: null })}
      onZoneDetail={vi.fn()}
      onRegional={vi.fn()}
      edge={edge}
    />,
  );
  return edge;
}

describe('CloudFront', () => {
  it('lists distributions, filters by name and shows the detail', async () => {
    setup();
    await userEvent.click(screen.getByRole('button', { name: 'CloudFront' }));
    expect(await screen.findByText('d1.cloudfront.net')).toBeInTheDocument();
    expect(screen.getByText('d2.cloudfront.net')).toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Search distributions'), 'www.example');
    expect(screen.queryByText('d2.cloudfront.net')).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'E1AAA' }));
    expect(screen.getByRole('region', { name: 'Details of E1AAA' })).toBeInTheDocument();
    expect(screen.getAllByText('bucket.s3.amazonaws.com (S3)')).toHaveLength(2);
  });

  it('problems only keeps the disabled distribution', async () => {
    setup();
    await userEvent.click(screen.getByRole('button', { name: 'CloudFront' }));
    await screen.findByText('d1.cloudfront.net');
    await userEvent.click(screen.getByLabelText(/Problems only/));
    expect(screen.queryByText('d1.cloudfront.net')).not.toBeInTheDocument();
    expect(screen.getByText('d2.cloudfront.net')).toBeInTheDocument();
  });

  it('shows a denied message for this list only', async () => {
    setup({
      distributions: vi
        .fn()
        .mockResolvedValue({
          items: [],
          denied: 'Access denied: cannot call cloudfront:ListDistributions',
        }),
    });
    await userEvent.click(screen.getByRole('button', { name: 'CloudFront' }));
    expect(await screen.findByText(/cloudfront:ListDistributions/)).toBeInTheDocument();
    expect(screen.queryByText('No distributions found.')).not.toBeInTheDocument();
  });
});

describe('ACM certificates', () => {
  it('highlights expiring and pending certificates and loads the detail', async () => {
    const edge = setup();
    await userEvent.click(screen.getByRole('button', { name: 'Certificates (ACM)' }));
    expect(await screen.findByText('soon.example.test')).toBeInTheDocument();
    expect(screen.getByText('Expires soon')).toBeInTheDocument();
    expect(screen.getAllByText('Needs attention')).toHaveLength(1);
    await userEvent.click(screen.getByLabelText(/Problems only/));
    expect(screen.queryByRole('button', { name: 'api.example.test' })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'soon.example.test' }));
    await waitFor(() => expect(edge.certificate).toHaveBeenCalled());
    expect(await screen.findByText('api.example.test, api2.example.test')).toBeInTheDocument();
    expect(screen.getByText(/loadbalancer\/app\/x/)).toBeInTheDocument();
  });

  it('asks for us-east-1 too when the toggle is on', async () => {
    const edge = setup();
    await userEvent.click(screen.getByRole('button', { name: 'Certificates (ACM)' }));
    await screen.findByText('soon.example.test');
    expect(edge.certificates).toHaveBeenLastCalledWith(false);
    await userEvent.click(screen.getByLabelText(/Also show us-east-1/));
    await waitFor(() => expect(edge.certificates).toHaveBeenLastCalledWith(true));
  });

  it('shows the denied note of a region while the rest is listed', async () => {
    setup({
      certificates: vi.fn().mockResolvedValue({
        items: [cert()],
        notes: ['us-east-1: Access denied: this identity cannot call acm:ListCertificates'],
      }),
    });
    await userEvent.click(screen.getByRole('button', { name: 'Certificates (ACM)' }));
    expect(await screen.findByText(/us-east-1: Access denied/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'api.example.test' })).toBeInTheDocument();
  });
});
