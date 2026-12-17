import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { Inventory, MAX_TABS, tabTitle, type InventoryApi } from './Inventory';
import { JsonViewer } from './JsonViewer';
import { BASE_COLUMNS, toCsv } from './inventoryModel';
import type { InventoryListingDto } from '../../generated/InventoryListingDto';
import type { InventoryRowDto } from '../../generated/InventoryRowDto';
import { ctx } from '../../test-utils';

const row = (i: number, over: Partial<InventoryRowDto> = {}): InventoryRowDto => ({
  index: i,
  resource_id: `i-${String(i).padStart(4, '0')}`,
  resource_name: `web-${i}`,
  resource_type: 'AWS::EC2::Instance',
  account_id: i % 2 === 0 ? '111111111111' : '222222222222',
  region: 'eu-west-1',
  availability_zone: 'eu-west-1a',
  created: null,
  arn: null,
  tags: [`Name=web-${i}`],
  values: [],
  ...over,
});

const listing = (
  rows: InventoryRowDto[],
  over: Partial<InventoryListingDto> = {},
): InventoryListingDto => ({
  id: 1,
  aggregator: 'org-aggregator',
  query: "SELECT resourceId, resourceName WHERE resourceType = 'AWS::EC2::Instance'",
  rows,
  fields: [],
  field_keys: ['configuration.instanceType', 'configuration.state.name'],
  more: false,
  capped: false,
  limit: 5000,
  skipped: 0,
  calls: 4,
  ...over,
});

const ITEM = JSON.stringify({
  resourceId: 'i-0001',
  accountId: '222222222222',
  configurationItemStatus: 'OK',
  tags: { Name: 'web-1' },
  configuration: { instanceType: 't3.micro', state: { name: 'running', code: 16 }, ebs: true },
  supplementaryConfiguration: {},
  relationships: [{ resourceId: 'subnet-1', relationshipName: 'Is contained in Subnet' }],
});

function mockApi(over: Partial<InventoryApi> = {}): InventoryApi {
  return {
    inventorySelectContext: vi.fn(async () => ctx({ profile: 'admin', region: 'eu-west-1' })),
    inventoryListAggregators: vi.fn(async () => ({
      items: [
        {
          name: 'org-aggregator',
          source: 'Organization',
          accounts: [],
          regions: [],
          all_regions: true,
        },
        {
          name: 'workloads',
          source: 'Accounts',
          accounts: ['111111111111'],
          regions: ['eu-west-1'],
          all_regions: false,
        },
      ],
      calls: 1,
    })),
    inventoryCounts: vi.fn(async (_a: string, group: string) =>
      group === 'resource_type'
        ? {
            items: [
              { key: 'AWS::EC2::Instance', count: 330 },
              { key: 'AWS::S3::Bucket', count: 45 },
            ],
            total: 375,
            calls: 2,
          }
        : group === 'account_id'
          ? {
              items: [
                { key: '111111111111', count: 110 },
                { key: '222222222222', count: 110 },
              ],
              total: 220,
              calls: 3,
            }
          : { items: [{ key: 'eu-west-1', count: 220 }], total: 220, calls: 4 },
    ),
    inventoryRun: vi.fn(async () => listing([row(0), row(1), row(2)], { more: true })),
    inventoryMore: vi.fn(async () => listing([row(0), row(1), row(2), row(3)])),
    inventoryActivate: vi.fn(async (id: number) => listing([row(id), row(id + 10)], { id })),
    inventoryView: vi.fn(async (fields: string[]) =>
      listing(
        [0, 1, 2].map((i) =>
          row(i, { values: fields.map(() => (i === 1 ? 'm5.large' : 't3.micro')) }),
        ),
        { fields },
      ),
    ),
    inventoryGetItem: vi.fn(async () => ({ json: ITEM, from_query: false, note: null, calls: 5 })),
    ...over,
  } as InventoryApi;
}

const profiles = [
  { name: 'dev', kind: 'sso' },
  { name: 'org-config-admin', kind: 'sso' },
] as const;

async function pick(label: string | RegExp, text: string) {
  const box = screen.getByRole('combobox', { name: label });
  await userEvent.click(box);
  await userEvent.keyboard(text);
  await userEvent.keyboard('{Enter}');
}

async function toListing(api: InventoryApi) {
  render(<Inventory profiles={[...profiles]} api={api} />);
  await pick('Aggregator profile', 'config');
  await userEvent.type(screen.getByRole('textbox', { name: 'Aggregator region' }), 'eu-west-1');
  await userEvent.click(screen.getByRole('button', { name: 'Use account' }));
  await waitFor(() => expect(screen.getByTestId('inv-account')).toHaveTextContent('123456789012'));
  await waitFor(() =>
    expect(screen.getByRole('combobox', { name: /^Aggregator \(2\)/ })).toBeEnabled(),
  );
  await pick(/^Aggregator \(/, 'org');
  await waitFor(() =>
    expect(screen.getByRole('combobox', { name: /^Resource type/ })).toBeEnabled(),
  );
  await pick(/^Resource type/, 'ec2');
  await waitFor(() => expect(screen.getByRole('combobox', { name: 'Account' })).toBeEnabled());
}

describe('inventory selector flow', () => {
  it('enables each step after the previous and runs with validated parts only', async () => {
    const api = mockApi();
    await toListing(api);
    expect(api.inventorySelectContext).toHaveBeenCalledWith('org-config-admin', 'eu-west-1');
    expect(api.inventoryCounts).toHaveBeenCalledWith(
      'org-aggregator',
      'account_id',
      'AWS::EC2::Instance',
      null,
    );
    await pick('Account', '2222');
    await userEvent.click(screen.getByRole('button', { name: 'Run query' }));
    expect(api.inventoryRun).toHaveBeenCalledWith({
      aggregator: 'org-aggregator',
      resource_type: 'AWS::EC2::Instance',
      search: null,
      account_id: '222222222222',
      region: null,
      limit: 5000,
      fields: [],
    });
    await screen.findByTestId('inv-query');
    expect(screen.getByTestId('inv-query')).toHaveTextContent(
      "resourceType = 'AWS::EC2::Instance'",
    );
    expect(screen.getByTestId('inv-count')).toHaveTextContent('3 loaded (110 discovered)');
    expect(screen.getByTestId('inv-calls')).toHaveTextContent('4');
    await userEvent.click(screen.getByRole('button', { name: 'Load more' }));
    await waitFor(() => expect(screen.getByTestId('inv-count')).toHaveTextContent('4 loaded'));
    expect(screen.queryByRole('button', { name: 'Load more' })).toBeNull();
  });

  it('shows the step error and keeps the earlier steps', async () => {
    const api = mockApi({
      inventoryListAggregators: vi.fn(async () => {
        throw {
          kind: 'AccessDenied',
          user_message: 'Access denied',
          detail_redacted: '',
          denied_action: { action: 'config:DescribeConfigurationAggregators', resource: null },
          recoverable: true,
        };
      }),
    });
    render(<Inventory profiles={[...profiles]} api={api} />);
    await userEvent.type(screen.getByRole('textbox', { name: 'Aggregator region' }), 'eu-west-1');
    await userEvent.click(screen.getByRole('button', { name: 'Use account' }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('config:DescribeConfigurationAggregators');
    expect(screen.getByTestId('inv-account')).toHaveTextContent('123456789012');
  });

  it('renders hostile names as text', async () => {
    const api = mockApi({
      inventoryRun: vi.fn(async () =>
        listing([row(0, { resource_name: '<img src=x onerror=alert(1)>' })]),
      ),
    });
    await toListing(api);
    await userEvent.click(screen.getByRole('button', { name: 'Run query' }));
    expect(await screen.findByText('<img src=x onerror=alert(1)>')).toBeInTheDocument();
    expect(document.querySelector('img')).toBeNull();
  });
});

describe('inventory table', () => {
  it('searches, sorts, picks columns and opens the detail', async () => {
    const api = mockApi();
    await toListing(api);
    await userEvent.click(screen.getByRole('button', { name: 'Run query' }));
    await screen.findByTestId('inv-query');
    const table = screen.getByRole('table');
    expect(within(table).getAllByRole('row')).toHaveLength(4);

    await userEvent.type(screen.getByRole('searchbox', { name: 'Search' }), 'web-2');
    expect(within(table).getAllByRole('row')).toHaveLength(2);
    await userEvent.clear(screen.getByRole('searchbox', { name: 'Search' }));

    const nameHead = screen.getByRole('columnheader', { name: /Name/ });
    await userEvent.click(within(nameHead).getByRole('button'));
    await userEvent.click(within(nameHead).getByRole('button'));
    expect(nameHead).toHaveAttribute('aria-sort', 'descending');
    expect(within(table).getAllByRole('row')[1]).toHaveTextContent('web-2');

    await userEvent.click(screen.getByRole('button', { name: /^Columns/ }));
    const picker = screen.getByRole('dialog', { name: 'Columns' });
    await userEvent.click(within(picker).getByRole('checkbox', { name: 'instanceType' }));
    expect(api.inventoryView).toHaveBeenCalledWith(['configuration.instanceType']);
    expect(await screen.findByRole('columnheader', { name: /instanceType/ })).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog', { name: 'Columns' })).toBeNull();

    const first = within(screen.getByRole('table')).getAllByRole('row')[1];
    first?.focus();
    await userEvent.keyboard('{Enter}');
    const detail = await screen.findByRole('complementary', { name: 'Configuration item' });
    expect(api.inventoryGetItem).toHaveBeenCalledTimes(1);
    expect(await within(detail).findByRole('tab', { name: 'Metadata' })).toBeInTheDocument();
  });

  it('builds CSV that a spreadsheet cannot run as a formula', () => {
    const csv = toCsv(
      [row(0, { resource_name: '=HYPERLINK("x")', tags: ['a=1', 'b=2'] })],
      BASE_COLUMNS,
    );
    const lines = csv.trim().split('\r\n');
    expect(lines[0]).toBe('Name,Resource ID,Account,Region,Type,Tags');
    expect(lines[1]).toContain(`"'=HYPERLINK(""x"")"`);
    expect(lines[1]).toContain('"a=1, b=2"');
  });
});

describe('configuration item viewer', () => {
  it('shows sections as tabs, a typed tree, search and expand or collapse', async () => {
    render(<JsonViewer json={ITEM} fileName="x.json" />);
    expect(screen.getByRole('tab', { name: 'Metadata' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByText('"OK"')).toHaveClass('json-string');
    await userEvent.click(screen.getByRole('tab', { name: /Configuration/ }));
    expect(screen.getByText('16')).toHaveClass('json-number');
    expect(screen.getByText('true')).toHaveClass('json-boolean');
    await userEvent.click(screen.getByRole('button', { name: 'Collapse all' }));
    expect(screen.queryByText('16')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Expand all' }));
    expect(screen.getByText('16')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Collapse all' }));
    await userEvent.type(screen.getByRole('searchbox', { name: 'Search in item' }), 'running');
    expect(screen.getByText('1 match')).toBeInTheDocument();
    expect(document.querySelector('mark')).toHaveTextContent('running');
    await userEvent.click(screen.getByRole('tab', { name: /Relationships/ }));
    expect(screen.getByText('"subnet-1"')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('tab', { name: 'Raw' }));
    expect(document.querySelector('.json-raw')).toHaveTextContent('"instanceType": "t3.micro"');
    expect(screen.getByRole('button', { name: 'Download JSON' })).toBeInTheDocument();
  });

  it('shows text that is not JSON in the raw tab', () => {
    render(<JsonViewer json="not json <b>x</b>" fileName="x.json" />);
    expect(screen.getByRole('tab', { name: 'Raw' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByText('not json <b>x</b>')).toBeInTheDocument();
  });
});

describe('inventory result tabs', () => {
  let n = 0;
  const runs = () =>
    vi.fn(async () => {
      n += 1;
      return listing(
        Array.from({ length: n }, (_, i) => row(i)),
        { id: n },
      );
    });
  it('opens every run in a new tab, keeps each tab state and closes with X, middle-click and Mod+W', async () => {
    n = 0;
    const api = mockApi({ inventoryRun: runs() });
    await toListing(api);
    const run = () => userEvent.click(screen.getByRole('button', { name: 'Run query' }));
    await run();
    await screen.findByRole('tab', { name: /AWS::EC2::Instance · all\/all · 1$/ });
    await userEvent.type(screen.getByRole('searchbox', { name: 'Search' }), 'web-0');
    await run();
    await screen.findByRole('tab', { name: /· 2$/ });
    const tabs = screen.getAllByRole('tab');
    expect(tabs).toHaveLength(2);
    expect(tabs[1]).toHaveAttribute('aria-selected', 'true');
    // The new tab has its own, empty search.
    expect(screen.getByRole('searchbox', { name: 'Search' })).toHaveValue('');
    await userEvent.click(tabs[0] as HTMLElement);
    expect(api.inventoryActivate).toHaveBeenCalledWith(1, []);
    expect(screen.getByRole('searchbox', { name: 'Search' })).toHaveValue('web-0');
    // Middle-click closes the second tab, Mod+W the active one, X is a button per tab.
    await userEvent.pointer({
      keys: '[MouseMiddle]',
      target: screen.getAllByRole('tab')[1] as HTMLElement,
    });
    expect(screen.getAllByRole('tab')).toHaveLength(1);
    await run();
    await screen.findByRole('tab', { name: /· 3$/ });
    await userEvent.keyboard('{Control>}w{/Control}');
    expect(screen.getAllByRole('tab')).toHaveLength(1);
    await userEvent.click(screen.getByRole('button', { name: /^Close tab/ }));
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.queryByRole('table')).toBeNull();
  });
  it('keeps at most 10 tabs and clears them all on an aggregator change', async () => {
    n = 0;
    const api = mockApi({ inventoryRun: runs() });
    await toListing(api);
    for (let i = 0; i < MAX_TABS + 1; i += 1) {
      await userEvent.click(screen.getByRole('button', { name: 'Run query' }));
      await screen.findByRole('tab', { name: new RegExp(`· ${i + 1}$`) });
    }
    expect(screen.getAllByRole('tab')).toHaveLength(MAX_TABS);
    expect(screen.queryByRole('tab', { name: /· 1$/ })).toBeNull();
    expect(screen.getAllByText(/oldest was closed/).length).toBeGreaterThan(0);
    await pick(/^Aggregator \(/, 'work');
    await waitFor(() => expect(screen.queryByRole('tab')).toBeNull());
  });
  it('titles a tab with the type or search text, short account and region, and rows', () => {
    const req = {
      aggregator: 'a',
      resource_type: 'AWS::S3::Bucket',
      search: null,
      account_id: '111111111234',
      region: 'eu-west-1',
      limit: 5000,
      fields: [],
    };
    expect(tabTitle({ req, global: undefined }, 1200)).toBe(
      'AWS::S3::Bucket · …1234/eu-west-1 · 1,200',
    );
    expect(tabTitle({ req: { ...req, account_id: null, region: null }, global: '10.0' }, 3)).toBe(
      '"10.0" · all/all · 3',
    );
  });
});
