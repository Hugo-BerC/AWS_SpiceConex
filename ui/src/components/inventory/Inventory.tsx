import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { DrillView, type DrillPath } from '../DrillView';
import { toAppError, type api as realApi } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { ContextDto } from '../../generated/ContextDto';
import type { InventoryAggregatorDto } from '../../generated/InventoryAggregatorDto';
import type { InventoryCountListDto } from '../../generated/InventoryCountListDto';
import type { InventoryItemDto } from '../../generated/InventoryItemDto';
import type { InventoryListingDto } from '../../generated/InventoryListingDto';
import type { InventoryRowDto } from '../../generated/InventoryRowDto';
import type { InventoryRunRequest } from '../../generated/InventoryRunRequest';
import { matchesShortcut } from '../../shortcuts';
import type { ProfileDto } from '../../generated/ProfileDto';
import { Combobox, type ComboOption } from '../Combobox';
import { usePreselectRegion } from '../usePreselectRegion';
import { JsonViewer } from './JsonViewer';
import {
  BASE_COLUMNS,
  copyText,
  downloadText,
  fieldColumns,
  fieldLabel,
  filterRows,
  safeName,
  sortRows,
  toCsv,
  type Column,
  type Sort,
} from './inventoryModel';

export type InventoryApi = Pick<
  typeof realApi,
  | 'inventorySelectContext'
  | 'inventoryListAggregators'
  | 'inventoryCounts'
  | 'inventoryRun'
  | 'inventoryMore'
  | 'inventoryActivate'
  | 'inventoryView'
  | 'inventoryGetItem'
>;

interface Props {
  profiles: ProfileDto[];
  api: InventoryApi;
  /** The profile's configured region, `null` when unset. When given, choosing a profile fills
   * the aggregator region with it (eu-west-1 when unset); the user can still change it. */
  loadRegion?: (profile: string) => Promise<string | null>;
}

const ALL = '';
/** At most this many result tabs; the oldest closes first (the backend keeps the same number). */
export const MAX_TABS = 10;
/** Table state of one result tab, saved while another tab is shown. */
interface TabView {
  search: string;
  typeFilter: string;
  sort: Sort | null;
  fields: string[];
  selected: number | null;
  item: InventoryItemDto | null;
  itemError: AppErrorDto | null;
  scroll: number;
}
/** One result set: the request that made it (for Refresh), its rows and its table state. */
interface Tab {
  key: number;
  req: InventoryRunRequest;
  global: string | undefined;
  expected: number | null;
  listing: InventoryListingDto;
  view: TabView;
}
/** Resource type or search text, account and region in short form, and the row count. */
export function tabTitle(t: Pick<Tab, 'req' | 'global'>, rows: number): string {
  const what = t.global !== undefined ? `"${t.global}"` : t.req.resource_type;
  const acct = t.req.account_id === null ? 'all' : `…${t.req.account_id.slice(-4)}`;
  const reg = t.req.region ?? 'all';
  return `${what} · ${acct}/${reg} · ${rows.toLocaleString('en-US')}`;
}
function emptyView(fields: string[]): TabView {
  return {
    search: '',
    typeFilter: '',
    sort: null,
    fields,
    selected: null,
    item: null,
    itemError: null,
    scroll: 0,
  };
}
/** The scrolling box of the result table (the table wrapper, or the body itself). */
function scrollBox(el: HTMLElement | null): HTMLElement | null {
  return el?.querySelector<HTMLElement>('.table-wrap') ?? el;
}
const fmt = (n: number) => n.toLocaleString('en-US');

function ErrorText({ error }: { error: AppErrorDto | null }) {
  if (error === null) return null;
  return (
    <p role="alert" className="inv-error">
      {error.user_message}
      {error.denied_action !== null && (
        <>
          {' '}
          Denied action: <code>{error.denied_action.action}</code>
        </>
      )}
    </p>
  );
}

type StepState = 'done' | 'current' | 'todo';

function Steps({ states }: { states: [StepState, StepState, StepState, StepState] }) {
  const labels = ['Aggregator account', 'Aggregator', 'Resource type', 'Account (optional)'];
  return (
    <ol className="inv-steps" aria-label="Steps">
      {labels.map((l, i) => (
        <li
          key={l}
          data-state={states[i]}
          aria-current={states[i] === 'current' ? 'step' : undefined}
        >
          <span className="inv-step-num" aria-hidden="true">
            {states[i] === 'done' ? '\u2713' : i + 1}
          </span>
          {l}
          {states[i] === 'done' && <span className="sr-only"> (done)</span>}
        </li>
      ))}
    </ol>
  );
}

function ColumnPicker({
  keys,
  chosen,
  onChange,
  onClose,
}: {
  keys: string[];
  chosen: string[];
  onChange: (fields: string[]) => void;
  onClose: () => void;
}) {
  const [q, setQ] = useState('');
  const needle = q.trim().toLowerCase();
  const shown = keys.filter((k) => fieldLabel(k).toLowerCase().includes(needle));
  return (
    <div
      className="inv-picker"
      role="dialog"
      aria-label="Columns"
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.stopPropagation();
          onClose();
        }
      }}
    >
      <div className="inv-picker-head">
        <strong>Configuration fields</strong>
        <span className="badge">{chosen.length}</span>
        <span className="json-tools-gap" />
        <button
          type="button"
          className="link"
          disabled={chosen.length === 0}
          onClick={() => onChange([])}
        >
          Clear
        </button>
        <button type="button" onClick={onClose}>
          Done
        </button>
      </div>
      <label>
        <span className="sr-only">Filter fields</span>
        <input
          type="search"
          placeholder="Filter fields"
          value={q}
          autoFocus
          onChange={(e) => setQ(e.target.value)}
        />
      </label>
      {keys.length === 0 ? (
        <p className="empty">No configuration fields in the loaded rows.</p>
      ) : (
        <ul className="inv-picker-list">
          {shown.map((k) => (
            <li key={k}>
              <label className="inline">
                <input
                  type="checkbox"
                  checked={chosen.includes(k)}
                  disabled={!chosen.includes(k) && chosen.length >= 30}
                  onChange={(e) =>
                    onChange(e.target.checked ? [...chosen, k] : chosen.filter((c) => c !== k))
                  }
                />
                <span className="mono">{fieldLabel(k)}</span>
              </label>
            </li>
          ))}
          {shown.length === 0 && <li className="empty">No field matches.</li>}
        </ul>
      )}
    </div>
  );
}

function ResultTable({
  rows,
  cols,
  sort,
  onSort,
  selected,
  onSelect,
}: {
  rows: InventoryRowDto[];
  cols: Column[];
  sort: Sort | null;
  onSort: (col: string) => void;
  selected: number | null;
  onSelect: (index: number) => void;
}) {
  const onKey = (e: KeyboardEvent<HTMLTableRowElement>, index: number) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      onSelect(index);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next =
        e.key === 'ArrowDown'
          ? e.currentTarget.nextElementSibling
          : e.currentTarget.previousElementSibling;
      if (next instanceof HTMLElement) next.focus();
    }
  };
  return (
    <div className="table-wrap inv-table">
      <table>
        <thead>
          <tr>
            {cols.map((c) => {
              const dir = sort?.col === c.id ? sort.dir : null;
              return (
                <th
                  key={c.id}
                  scope="col"
                  className={`w-${c.width}`}
                  aria-sort={dir === null ? 'none' : dir === 'asc' ? 'ascending' : 'descending'}
                >
                  <button
                    type="button"
                    className="inv-sort"
                    title={c.id}
                    onClick={() => onSort(c.id)}
                  >
                    {c.label}
                    <span aria-hidden="true" className="inv-sort-mark">
                      {dir === 'asc' ? '\u25B2' : dir === 'desc' ? '\u25BC' : ''}
                    </span>
                  </button>
                </th>
              );
            })}
            <th scope="col" className="inv-copy">
              <span className="sr-only">Copy</span>
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr
              key={r.index}
              tabIndex={0}
              className={selected === r.index ? 'selected' : undefined}
              aria-selected={selected === r.index}
              onClick={() => onSelect(r.index)}
              onKeyDown={(e) => onKey(e, r.index)}
            >
              {cols.map((c) => {
                const v = c.value(r);
                return (
                  <td key={c.id} className={`inv-cell w-${c.width}`} title={v}>
                    {v}
                  </td>
                );
              })}
              <td className="inv-copy">
                <button
                  type="button"
                  aria-label={`Copy ID ${r.resource_id}`}
                  title="Copy resource ID"
                  onClick={(e) => {
                    e.stopPropagation();
                    void copyText(r.resource_id);
                  }}
                >
                  ID
                </button>
                {r.arn !== null && (
                  <button
                    type="button"
                    aria-label={`Copy ARN ${r.arn}`}
                    title="Copy ARN"
                    onClick={(e) => {
                      e.stopPropagation();
                      void copyText(r.arn ?? '');
                    }}
                  >
                    ARN
                  </button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function DetailPanel({
  row,
  item,
  error,
  onClose,
}: {
  row: InventoryRowDto;
  item: InventoryItemDto | null;
  error: AppErrorDto | null;
  onClose: () => void;
}) {
  return (
    <aside className="inv-detail" aria-label="Configuration item">
      <div className="inv-detail-head">
        <div>
          <h3 title={row.resource_name ?? row.resource_id}>
            {row.resource_name ?? row.resource_id}
          </h3>
          <p className="inv-detail-sub mono">
            {row.resource_type} · {row.account_id} · {row.region}
          </p>
        </div>
        <button type="button" onClick={onClose} aria-label="Close detail">
          Close
        </button>
      </div>
      <ErrorText error={error} />
      {item === null && error === null && (
        <p className="empty" role="status">
          Loading the configuration item...
        </p>
      )}
      {item !== null && (
        <>
          {item.note !== null && (
            <p className="warnbox" role="status">
              {item.note}
            </p>
          )}
          <JsonViewer
            key={row.index}
            json={item.json}
            fileName={`${safeName(row.resource_type)}-${safeName(row.resource_id)}.json`}
          />
        </>
      )}
    </aside>
  );
}

/** Resources of an AWS Config aggregator through advanced query (ADR-0017). Read-only. It has its
 * own context (the delegated administrator or aggregator account), shown in its header, and any
 * change of that context clears every result. Every value came from AWS and is rendered as text. */
export function Inventory({ profiles, api, loadRegion }: Props) {
  const [profile, setProfile] = useState('');
  const [regionInput, setRegionInput] = useState('');
  const [ctx, setCtx] = useState<ContextDto | null>(null);
  const [ctxBusy, setCtxBusy] = useState(false);
  const [ctxError, setCtxError] = useState<AppErrorDto | null>(null);
  const [aggs, setAggs] = useState<InventoryAggregatorDto[] | null>(null);
  const [aggError, setAggError] = useState<AppErrorDto | null>(null);
  const [aggregator, setAggregator] = useState('');
  const [types, setTypes] = useState<InventoryCountListDto | null>(null);
  const [typesError, setTypesError] = useState<AppErrorDto | null>(null);
  const [rtype, setRtype] = useState('');
  const [accounts, setAccounts] = useState<InventoryCountListDto | null>(null);
  const [regions, setRegions] = useState<InventoryCountListDto | null>(null);
  const [account, setAccount] = useState(ALL);
  const [region, setRegion] = useState(ALL);
  const [limit, setLimit] = useState(5000);
  const [listing, setListing] = useState<InventoryListingDto | null>(null);
  const [listBusy, setListBusy] = useState(false);
  const [listError, setListError] = useState<AppErrorDto | null>(null);
  const [fields, setFields] = useState<string[]>([]);
  const [picker, setPicker] = useState(false);
  const [search, setSearch] = useState('');
  const [globalQ, setGlobalQ] = useState('');
  const [typeFilter, setTypeFilter] = useState('');
  const [sort, setSort] = useState<Sort | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [item, setItem] = useState<InventoryItemDto | null>(null);
  const [itemError, setItemError] = useState<AppErrorDto | null>(null);
  const [calls, setCalls] = useState(0);
  const [notice, setNotice] = useState('');
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [activeKey, setActiveKey] = useState<number | null>(null);
  const tabSeq = useRef(0);
  // Settles when the backend has switched to the listing of the shown tab.
  const ready = useRef<Promise<unknown>>(Promise.resolve());
  const bodyRef = useRef<HTMLDivElement>(null);
  const pendingScroll = useRef<number | null>(null);
  // Bumped by every context change and every new listing: late answers of older ones are dropped.
  const epoch = useRef(0);

  const chosenProfile = profile !== '' ? profile : (profiles[0]?.name ?? '');
  usePreselectRegion(chosenProfile, loadRegion, setRegionInput);
  const profileOptions = useMemo(
    () => profiles.map((p) => ({ value: p.name, label: p.name })),
    [profiles],
  );

  const resetFrom = (step: 'context' | 'aggregator' | 'type') => {
    if (step === 'context') {
      setAggs(null);
      setAggError(null);
      setAggregator('');
    }
    if (step !== 'type') {
      setTypes(null);
      setTypesError(null);
      setRtype('');
    }
    setAccounts(null);
    setRegions(null);
    setAccount(ALL);
    setRegion(ALL);
    setListError(null);
    // A new resource type keeps the open tabs; a context or aggregator change clears them.
    if (step === 'type') return;
    setTabs([]);
    setActiveKey(null);
    setLastGlobal(undefined);
    setListing(null);
    setSelected(null);
    setItem(null);
    setItemError(null);
    setSearch('');
    setSort(null);
  };

  const track = (n: number) => setCalls((c) => Math.max(c, n));

  const selectContext = () => {
    const e = ++epoch.current;
    resetFrom('context');
    setCtx(null);
    setCalls(0);
    setCtxError(null);
    setCtxBusy(true);
    api.inventorySelectContext(chosenProfile, regionInput.trim()).then(
      (c) => {
        if (e !== epoch.current) return;
        setCtxBusy(false);
        setCtx(c);
        api.inventoryListAggregators().then(
          (l) => {
            if (e !== epoch.current) return;
            setAggs(l.items);
            track(l.calls);
            if (l.items.length === 1 && l.items[0] !== undefined)
              chooseAggregator(l.items[0].name, e);
          },
          (err: unknown) => {
            if (e === epoch.current) setAggError(toAppError(err));
          },
        );
      },
      (err: unknown) => {
        if (e !== epoch.current) return;
        setCtxBusy(false);
        setCtxError(toAppError(err));
      },
    );
  };

  const chooseAggregator = (name: string, e = epoch.current) => {
    resetFrom('aggregator');
    setAggregator(name);
    if (name === '') return;
    api.inventoryCounts(name, 'resource_type', null, null).then(
      (t) => {
        if (e !== epoch.current) return;
        setTypes(t);
        track(t.calls);
      },
      (err: unknown) => {
        if (e === epoch.current) setTypesError(toAppError(err));
      },
    );
  };

  const chooseType = (t: string) => {
    const e = epoch.current;
    resetFrom('type');
    setRtype(t);
    if (t === '') return;
    api.inventoryCounts(aggregator, 'account_id', t, null).then(
      (a) => {
        if (e !== epoch.current) return;
        setAccounts(a);
        track(a.calls);
      },
      () => {
        // The account list is optional: without it the listing runs for all accounts.
        if (e === epoch.current) setAccounts({ items: [], total: 0, calls: 0 });
      },
    );
    api.inventoryCounts(aggregator, 'aws_region', t, null).then(
      (r) => {
        if (e !== epoch.current) return;
        setRegions(r);
        track(r.calls);
      },
      () => {
        if (e === epoch.current) setRegions({ items: [], total: 0, calls: 0 });
      },
    );
  };

  const [lastGlobal, setLastGlobal] = useState<string | undefined>(undefined);
  /** Save the shown tab's table state into the list before another tab is shown. */
  const saveActive = (ts: Tab[]): Tab[] => {
    if (listing === null) return ts;
    const view: TabView = {
      search,
      typeFilter,
      sort,
      fields,
      selected,
      item,
      itemError,
      scroll: scrollBox(bodyRef.current)?.scrollTop ?? 0,
    };
    return ts.map((t) => (t.key === activeKey ? { ...t, listing, view } : t));
  };
  const restore = (t: Tab) => {
    setListing(t.listing);
    setLastGlobal(t.global);
    setSearch(t.view.search);
    setTypeFilter(t.view.typeFilter);
    setSort(t.view.sort);
    setFields(t.view.fields);
    setSelected(t.view.selected);
    setItem(t.view.item);
    setItemError(t.view.itemError);
    setListError(null);
    setPicker(false);
    pendingScroll.current = t.view.scroll;
    setActiveKey(t.key);
  };
  useEffect(() => {
    const box = scrollBox(bodyRef.current);
    if (pendingScroll.current === null || box === null) return;
    box.scrollTop = pendingScroll.current;
    pendingScroll.current = null;
  }, [activeKey, listing]);
  /** Make the backend page and open items of tab `t`; later calls wait for it. */
  const activate = (t: Tab) => {
    const e = epoch.current;
    const p = api.inventoryActivate(t.listing.id, t.view.fields);
    ready.current = p.catch(() => undefined);
    p.then(
      (l) => {
        if (e === epoch.current) setListing(l);
      },
      (err: unknown) => {
        if (e === epoch.current) setListError(toAppError(err));
      },
    );
  };

  /** Every run opens a new tab. With `replace` (Refresh) the same request reruns in that tab. */
  const runQuery = (globalText?: string, replace?: Tab) => {
    const req: InventoryRunRequest = replace?.req ?? {
      aggregator,
      resource_type: globalText === undefined ? rtype : '',
      search: globalText ?? null,
      account_id: account === ALL ? null : account,
      region: region === ALL ? null : region,
      limit,
      fields,
    };
    const global = replace !== undefined ? replace.global : globalText;
    const exp =
      replace !== undefined ? replace.expected : globalText === undefined ? expected : null;
    const e = ++epoch.current;
    setListBusy(true);
    setListError(null);
    const run = api.inventoryRun({ ...req, fields: replace?.view.fields ?? req.fields });
    ready.current = run.catch(() => undefined);
    run.then(
      (l) => {
        if (e !== epoch.current) return;
        setListBusy(false);
        track(l.calls);
        const tab: Tab = {
          key: replace?.key ?? ++tabSeq.current,
          req,
          global,
          expected: exp,
          listing: l,
          view: emptyView(l.fields),
        };
        const saved = saveActive(tabs);
        let next =
          replace !== undefined ? saved.map((t) => (t.key === tab.key ? tab : t)) : [...saved, tab];
        if (next.length > MAX_TABS) {
          next = next.slice(-MAX_TABS);
          flash(`At most ${MAX_TABS} tabs: the oldest was closed`);
        }
        setTabs(next);
        restore(tab);
      },
      (err: unknown) => {
        if (e !== epoch.current) return;
        setListBusy(false);
        setListError(toAppError(err));
      },
    );
  };

  const switchTab = (key: number) => {
    const target = tabs.find((t) => t.key === key);
    if (key === activeKey || target === undefined) return;
    ++epoch.current;
    setTabs(saveActive(tabs));
    setListBusy(false);
    restore(target);
    activate(target);
  };

  const closeTab = (key: number) => {
    const i = tabs.findIndex((t) => t.key === key);
    const rest = tabs.filter((t) => t.key !== key);
    setTabs(rest);
    if (key !== activeKey) return;
    ++epoch.current;
    setListBusy(false);
    const next = rest[Math.min(i, rest.length - 1)];
    if (next !== undefined) {
      restore(next);
      activate(next);
    } else {
      setActiveKey(null);
      setListing(null);
      setSelected(null);
      setItem(null);
      setLastGlobal(undefined);
    }
  };

  // Mod+W closes the shown tab (registered in shortcuts.ts, listed in Help).
  useEffect(() => {
    const onKey = (ev: globalThis.KeyboardEvent) => {
      if (activeKey !== null && matchesShortcut(ev, 'close-tab')) {
        ev.preventDefault();
        closeTab(activeKey);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const loadMore = () => {
    const e = epoch.current;
    setListBusy(true);
    void ready.current.then(() =>
      api.inventoryMore(fields).then(
        (l) => {
          if (e !== epoch.current) return;
          setListBusy(false);
          setListing(l);
          track(l.calls);
        },
        (err: unknown) => {
          if (e !== epoch.current) return;
          setListBusy(false);
          setListError(toAppError(err));
        },
      ),
    );
  };

  const changeFields = (next: string[]) => {
    setFields(next);
    if (listing === null) return;
    const e = epoch.current;
    void ready.current.then(() =>
      api.inventoryView(next).then(
        (l) => {
          if (e === epoch.current) setListing(l);
        },
        (err: unknown) => {
          if (e === epoch.current) setListError(toAppError(err));
        },
      ),
    );
  };

  const itemReq = useRef(0);
  const openItem = (index: number) => {
    const e = epoch.current;
    const req = ++itemReq.current;
    setSelected(index);
    setItem(null);
    setItemError(null);
    void ready.current.then(() =>
      api.inventoryGetItem(index).then(
        (i) => {
          if (e !== epoch.current || req !== itemReq.current) return;
          setItem(i);
          track(i.calls);
        },
        (err: unknown) => {
          if (e === epoch.current && req === itemReq.current) setItemError(toAppError(err));
        },
      ),
    );
  };

  const cols = useMemo(() => [...BASE_COLUMNS, ...fieldColumns(listing?.fields ?? [])], [listing]);
  const shown = useMemo(
    () =>
      sortRows(
        filterRows(listing?.rows ?? [], cols, search).filter(
          (r) => typeFilter === '' || r.resource_type === typeFilter,
        ),
        cols,
        sort,
      ),
    [listing, cols, search, sort, typeFilter],
  );
  const typeCounts = useMemo(() => {
    const m = new Map<string, number>();
    for (const r of listing?.rows ?? []) m.set(r.resource_type, (m.get(r.resource_type) ?? 0) + 1);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [listing]);
  const selectedRow = listing?.rows.find((r) => r.index === selected) ?? null;
  // The open configuration item is one level below the list of resources.
  const invDrill = useMemo<DrillPath>(
    () => ({
      path:
        selectedRow === null
          ? []
          : [
              {
                key: String(selectedRow.index),
                label: selectedRow.resource_name ?? selectedRow.resource_id,
              },
            ],
      enter: () => undefined,
      back: () => setSelected(null),
      goTo: (depth: number) => {
        if (depth === 0) setSelected(null);
      },
      reset: () => setSelected(null),
    }),
    [selectedRow],
  );

  const aggOptions: ComboOption[] = (aggs ?? []).map((a) => ({
    value: a.name,
    label: a.name,
    hint:
      a.source === 'Organization'
        ? `organization, ${a.all_regions ? 'all regions' : a.regions.join(', ')}`
        : `${a.accounts.length} account${a.accounts.length === 1 ? '' : 's'}, ${
            a.all_regions ? 'all regions' : a.regions.join(', ')
          }`,
  }));
  const typeOptions: ComboOption[] = (types?.items ?? []).map((t) => ({
    value: t.key,
    label: t.key,
    hint: fmt(t.count),
  }));
  const allOption = (what: string, list: InventoryCountListDto | null): ComboOption => ({
    value: ALL,
    label: `All ${what}`,
    hint: list === null ? undefined : fmt(list.total),
  });
  const accountOptions: ComboOption[] = [
    allOption('accounts', accounts),
    ...(accounts?.items ?? []).map((a) => ({ value: a.key, label: a.key, hint: fmt(a.count) })),
  ];
  const regionOptions: ComboOption[] = [
    allOption('regions', regions),
    ...(regions?.items ?? []).map((a) => ({ value: a.key, label: a.key, hint: fmt(a.count) })),
  ];
  const expected = (() => {
    const t = types?.items.find((x) => x.key === rtype)?.count;
    if (account !== ALL) return accounts?.items.find((x) => x.key === account)?.count ?? null;
    if (region !== ALL) return regions?.items.find((x) => x.key === region)?.count ?? null;
    return t ?? null;
  })();

  const states: [StepState, StepState, StepState, StepState] = [
    ctx !== null ? 'done' : 'current',
    ctx === null ? 'todo' : aggregator !== '' ? 'done' : 'current',
    aggregator === '' ? 'todo' : rtype !== '' ? 'done' : 'current',
    rtype === '' ? 'todo' : listing !== null ? 'done' : 'current',
  ];

  const activeTab = tabs.find((t) => t.key === activeKey);
  const csv = () => toCsv(shown, cols);
  const flash = (text: string) => {
    setNotice(text);
    setTimeout(() => setNotice(''), 2500);
  };

  return (
    <section aria-label="Inventory" className="inventory">
      <div className="screen-head">
        <h2>Inventory</h2>
      </div>
      <header className="inv-context inv-card" aria-label="Inventory context">
        <dl className="context-facts">
          <div>
            <dt>Aggregator profile</dt>
            <dd data-testid="inv-profile">{ctx?.profile ?? 'none'}</dd>
          </div>
          <div>
            <dt>Account</dt>
            <dd data-testid="inv-account" title={ctx?.principal_arn}>
              {ctx?.account_id ?? 'none'}
            </dd>
          </div>
          <div>
            <dt>Region</dt>
            <dd data-testid="inv-region">{ctx?.region ?? 'none'}</dd>
          </div>
          <div>
            <dt>Calls</dt>
            <dd data-testid="inv-calls">{calls}</dd>
          </div>
        </dl>
        <p className="inv-hint">
          Independent of the main context. Pick the profile of the AWS Config delegated
          administrator (or aggregator) account and the aggregator&apos;s region.
        </p>
      </header>
      <Steps states={states} />
      <form
        className="inv-global inv-card"
        role="search"
        onSubmit={(e) => {
          e.preventDefault();
          if (aggregator !== '' && !listBusy && globalQ.trim().length >= 2)
            runQuery(globalQ.trim());
        }}
      >
        <label>
          Global search
          <input
            type="search"
            value={globalQ}
            placeholder="name, resource ID, ARN, IP address or tag value, across all resource types"
            maxLength={64}
            disabled={aggregator === ''}
            onChange={(e) => setGlobalQ(e.target.value)}
          />
        </label>
        <button
          type="submit"
          className="primary"
          disabled={aggregator === '' || listBusy || globalQ.trim().length < 2}
        >
          Search all types
        </button>
        {aggregator === '' && <span className="hint">Choose an aggregator first.</span>}
      </form>
      <details className="inv-form inv-browse inv-card" open>
        <summary>Browse by type</summary>
        <form
          className="inv-step"
          aria-label="Aggregator account"
          onSubmit={(e) => {
            e.preventDefault();
            if (chosenProfile !== '' && regionInput.trim() !== '') selectContext();
          }}
        >
          <Combobox
            label="Aggregator profile"
            className="profile-select"
            options={profileOptions}
            value={chosenProfile}
            placeholder="type to search"
            onChange={setProfile}
          />
          <label>
            Aggregator region
            <input
              value={regionInput}
              placeholder="eu-west-1"
              onChange={(e) => setRegionInput(e.target.value)}
            />
          </label>
          <button
            type="submit"
            className="primary"
            disabled={ctxBusy || chosenProfile === '' || regionInput.trim() === ''}
          >
            {ctxBusy ? 'Connecting...' : 'Use account'}
          </button>
        </form>
        <ErrorText error={ctxError} />
        <div className="inv-step" aria-label="Aggregator and resource" role="group">
          <Combobox
            label={`Aggregator${aggs === null ? '' : ` (${aggs.length})`}`}
            options={aggOptions}
            value={aggregator}
            disabled={aggs === null || aggs.length === 0}
            placeholder={
              ctx === null
                ? 'select the account first'
                : aggs === null
                  ? 'loading...'
                  : 'type to search'
            }
            onChange={(v) => chooseAggregator(v)}
          />
          <Combobox
            label={`Resource type${types === null ? '' : ` (${types.items.length})`}`}
            options={typeOptions}
            value={rtype}
            disabled={types === null || types.items.length === 0}
            placeholder={
              aggregator === ''
                ? 'choose an aggregator'
                : types === null
                  ? 'loading...'
                  : 'type to search'
            }
            onChange={chooseType}
          />
          <Combobox
            label="Account"
            options={accountOptions}
            value={account}
            disabled={rtype === '' || accounts === null}
            onChange={setAccount}
          />
          <Combobox
            label="Resource region"
            options={regionOptions}
            value={region}
            disabled={rtype === '' || regions === null}
            onChange={setRegion}
          />
          <label className="inv-limit">
            Row limit
            <input
              type="number"
              min={100}
              max={20000}
              step={100}
              value={limit}
              onChange={(e) =>
                setLimit(Math.min(20000, Math.max(100, Number(e.target.value) || 100)))
              }
            />
          </label>
          <button
            type="button"
            className="primary"
            disabled={rtype === '' || listBusy}
            onClick={() => runQuery()}
          >
            {listBusy && (listing === null || activeTab === undefined) ? 'Running...' : 'Run query'}
          </button>
        </div>
        <ErrorText error={aggError} />
        {aggs !== null && aggs.length === 0 && (
          <p className="empty">
            No configuration aggregator in this account and region. Check the profile and the region
            of the aggregator.
          </p>
        )}
        <ErrorText error={typesError} />
        {types !== null && types.items.length === 0 && (
          <p className="empty">The aggregator has no discovered resources.</p>
        )}
      </details>
      <ErrorText error={listError} />
      {tabs.length > 0 && (
        <div className="inv-tabs" role="tablist" aria-label="Result tabs">
          {tabs.map((t) => {
            const rows = (t.key === activeKey ? listing : t.listing)?.rows.length ?? 0;
            const title = tabTitle(t, rows);
            return (
              <div key={t.key} className="inv-tab" data-active={t.key === activeKey}>
                <button
                  type="button"
                  role="tab"
                  aria-selected={t.key === activeKey}
                  title={title}
                  onClick={() => switchTab(t.key)}
                  onAuxClick={(ev) => {
                    if (ev.button === 1) {
                      ev.preventDefault();
                      closeTab(t.key);
                    }
                  }}
                >
                  {title}
                </button>
                <button
                  type="button"
                  className="inv-tab-close"
                  aria-label={`Close tab ${title}`}
                  onClick={() => closeTab(t.key)}
                >
                  ✕
                </button>
              </div>
            );
          })}
        </div>
      )}
      {listing !== null && lastGlobal !== undefined && (
        <p className="inv-hint">Global search results for "{lastGlobal}".</p>
      )}
      {listing === null && !listBusy && rtype !== '' && listError === null && (
        <p className="empty">
          Run the query to list {expected === null ? 'the' : fmt(expected)} {rtype} resources.
        </p>
      )}
      {listing === null && listBusy && (
        <p className="empty" role="status">
          Running the advanced query...
        </p>
      )}
      {listing !== null && (
        <>
          <details className="inv-query">
            <summary>Query</summary>
            <pre className="mono" data-testid="inv-query">
              {listing.query}
            </pre>
          </details>
          <DrillView
            rootLabel="Resources"
            drill={invDrill}
            onRefresh={(depth) => {
              if (depth === 0) runQuery(activeTab?.global, activeTab);
              else if (selected !== null) openItem(selected);
            }}
            levels={[
              <>
                <div className="toolbar inv-toolbar">
                  <label>
                    Search
                    <input
                      type="search"
                      value={search}
                      placeholder="in loaded rows"
                      onChange={(e) => setSearch(e.target.value)}
                    />
                  </label>
                  <span className="count" role="status" data-testid="inv-count">
                    {search.trim() === ''
                      ? `${fmt(listing.rows.length)} loaded`
                      : `${fmt(shown.length)} of ${fmt(listing.rows.length)} loaded`}
                    {activeTab?.expected != null && ` (${fmt(activeTab.expected)} discovered)`}
                    {listing.capped && `, row limit ${fmt(listing.limit)} reached`}
                    {listing.skipped > 0 && `, ${listing.skipped} unreadable results skipped`}
                  </span>
                  {typeCounts.length > 1 && (
                    <div className="inv-chips" role="group" aria-label="Filter by resource type">
                      <button
                        type="button"
                        className="chip-btn"
                        aria-pressed={typeFilter === ''}
                        onClick={() => setTypeFilter('')}
                      >
                        All ({fmt(listing.rows.length)})
                      </button>
                      {typeCounts.map(([t, n]) => (
                        <button
                          key={t}
                          type="button"
                          className="chip-btn"
                          aria-pressed={typeFilter === t}
                          onClick={() => setTypeFilter(t)}
                        >
                          {t} ({fmt(n)})
                        </button>
                      ))}
                    </div>
                  )}
                  <span className="json-tools-gap" />
                  <div className="inv-picker-wrap">
                    <button type="button" aria-expanded={picker} onClick={() => setPicker(!picker)}>
                      Columns{fields.length > 0 && <span className="badge">{fields.length}</span>}
                    </button>
                    {picker && (
                      <ColumnPicker
                        keys={listing.field_keys}
                        chosen={fields}
                        onChange={changeFields}
                        onClose={() => setPicker(false)}
                      />
                    )}
                  </div>
                  <button
                    type="button"
                    disabled={shown.length === 0}
                    onClick={() => {
                      void copyText(csv()).then((ok) => flash(ok ? 'CSV copied' : 'Copy failed'));
                    }}
                  >
                    Copy CSV
                  </button>
                  <button
                    type="button"
                    disabled={shown.length === 0}
                    onClick={() =>
                      downloadText(
                        `inventory-${safeName(activeTab?.global ?? activeTab?.req.resource_type ?? rtype)}.csv`,
                        csv(),
                        'text/csv',
                      )
                    }
                  >
                    Download CSV
                  </button>
                  {listing.more && (
                    <button type="button" disabled={listBusy} onClick={loadMore}>
                      {listBusy ? 'Loading...' : 'Load more'}
                    </button>
                  )}
                  <span className="sr-only" role="status">
                    {notice}
                  </span>
                  {notice !== '' && <span className="inv-notice">{notice}</span>}
                </div>
                {listing.rows.length === 0 ? (
                  <p className="empty">The query returned no resources.</p>
                ) : (
                  <div className="inv-body" ref={bodyRef}>
                    {shown.length === 0 ? (
                      <p className="empty">No loaded row matches the search.</p>
                    ) : (
                      <ResultTable
                        rows={shown}
                        cols={cols}
                        sort={sort}
                        onSort={(c) =>
                          setSort((s) =>
                            s?.col !== c
                              ? { col: c, dir: 'asc' }
                              : s.dir === 'asc'
                                ? { col: c, dir: 'desc' }
                                : null,
                          )
                        }
                        selected={selected}
                        onSelect={openItem}
                      />
                    )}
                  </div>
                )}
              </>,
              ...(selectedRow === null
                ? []
                : [
                    <DetailPanel
                      key={selectedRow.index}
                      row={selectedRow}
                      item={item}
                      error={itemError}
                      onClose={() => setSelected(null)}
                    />,
                  ]),
            ]}
          />
        </>
      )}
    </section>
  );
}
