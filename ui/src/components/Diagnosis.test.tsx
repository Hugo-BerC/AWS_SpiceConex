import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import source from './Diagnosis.tsx?raw';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../App';
import { ctx, diagnosis, emitBackendEvent, fleet, mockBackend, node, Reject } from '../test-utils';

const NOT_READY = 'i-0123456789abcdef0';
const UNKNOWN = 'i-0123456789abcdef1';
const READY = 'i-0123456789abcdef2';
const original = window.matchMedia;

/** jsdom has no matchMedia. `wide` answers the 1500 px query the inspector uses. */
function setWidth(wide: boolean) {
  window.matchMedia = ((q: string) => ({
    matches: wide,
    media: q,
    addEventListener: () => {},
    removeEventListener: () => {},
  })) as unknown as typeof window.matchMedia;
}

const rows = () => [
  node(NOT_READY, { readiness: 'NotReady', not_ready_cause: 'ConnectionLost' }),
  node(UNKNOWN, { readiness: 'Unknown' }),
  node(READY),
];

async function start(over: Record<string, unknown> = {}, nodes = rows()) {
  mockBackend({ diagnose_node: (a: { node_id: string }) => diagnosis(a.node_id), ...over });
  const view = render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('warning', 'ready');
  await emitBackendEvent('context_changed', ctx());
  await emitBackendEvent('fleet_loaded', fleet(1, nodes));
  return view;
}

const calls = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'diagnose_node');
const button = (id: string) =>
  screen
    .queryAllByRole('button', { name: 'Why not reachable?' })
    .find((b) => b.closest('tr')?.querySelector('td.id')?.textContent === id) ?? null;
beforeEach(() => {
  window.localStorage.clear();
  document.documentElement.className = '';
});
afterEach(() => {
  window.matchMedia = original;
});

describe('section visibility', () => {
  it('offers the row button for NotReady and Unknown rows only', async () => {
    setWidth(false);
    await start();
    expect(button(NOT_READY)).not.toBeNull();
    expect(button(UNKNOWN)).not.toBeNull();
    expect(button(READY)).toBeNull();
  });

  it('shows the inspector section for a not-ready focused node and none for a Ready one', async () => {
    setWidth(true);
    const { container } = await start();
    await userEvent.click(screen.getByText(NOT_READY));
    const inspector = container.querySelector('.inspector');
    expect(inspector?.getAttribute('aria-hidden')).toBe('true');
    expect(inspector?.querySelector('.diagnosis h3')?.textContent).toBe('Why not reachable?');
    await userEvent.click(screen.getByText(READY));
    expect(container.querySelector('.inspector .diagnosis')).toBeNull();
    expect(calls()).toHaveLength(0);
  });
});

describe.each([
  ['1200 px', false],
  ['1600 px', true],
])('row expansion at %s', (_label, wide) => {
  it('opens with Enter and Space, closes again, and keeps aria-expanded and aria-controls in step', async () => {
    setWidth(wide);
    await start();
    const btn = button(NOT_READY) as HTMLElement;
    expect(btn).toHaveAttribute('aria-expanded', 'false');
    expect(btn).not.toHaveAttribute('aria-controls');
    btn.focus();
    await userEvent.keyboard('{Enter}');
    const panel = await screen.findByRole('region', {
      name: /Why not reachable\? i-0123456789abcdef0/,
    });
    expect(btn).toHaveAttribute('aria-expanded', 'true');
    expect(btn.getAttribute('aria-controls')).toBe(panel.id);
    expect(panel.closest('td')).toHaveAttribute('colspan', '7');
    await userEvent.keyboard(' ');
    expect(btn).toHaveAttribute('aria-expanded', 'false');
    expect(screen.queryByRole('region', { name: /Why not reachable\?/ })).toBeNull();
  });
});

describe('content', () => {
  it('shows 8 findings with a status word each, the headline, the data age and 7 not-checked items', async () => {
    setWidth(false);
    await start();
    await userEvent.click(button(NOT_READY) as HTMLElement);
    const panel = await screen.findByRole('region', { name: /Why not reachable\?/ });
    const findings = panel.querySelectorAll('.diagnosis-findings > li');
    expect(findings).toHaveLength(8);
    const words = [...findings].map((li) => li.querySelector('.chip')?.textContent);
    expect(new Set(words)).toEqual(new Set(['Problem', 'Clear', 'Unknown', 'Note']));
    expect(panel.querySelector('.chip[data-state="not-ready"]')).not.toBeNull();
    expect(panel.querySelector('.chip[data-state="ready"]')).not.toBeNull();
    expect(panel.querySelector('.chip[data-state="unknown"]')).not.toBeNull();
    expect(panel.querySelector('.chip[data-state="unmanaged"]')).not.toBeNull();
    expect(within(panel).getByText('2 problems found in the loaded data.')).toBeInTheDocument();
    expect(panel).toHaveTextContent('Based on the fleet loaded at 2026-12-10 09:30 UTC');
    expect(within(panel).getByText('Why ec2_state is unknown.')).toBeInTheDocument();
    expect(within(panel).getByText('value_ssm_read')).toBeInTheDocument();
    expect(within(panel).getByRole('heading', { name: 'Not checked by this app' })).toBeVisible();
    expect(panel.querySelectorAll('.diagnosis-not-checked > li')).toHaveLength(7);
  });

  it('shows a documentation link as copyable text and never opens it', async () => {
    setWidth(false);
    const open = vi.spyOn(window, 'open');
    await start();
    await userEvent.click(button(NOT_READY) as HTMLElement);
    const panel = await screen.findByRole('region', { name: /Why not reachable\?/ });
    expect(panel.querySelector('code')?.textContent).toMatch(/^https:\/\/docs\.aws\.amazon\.com\//);
    expect(panel.querySelector('a')).toBeNull();
    open.mockRestore();
  });

  it('Refresh fleet calls the existing load_fleet(true), not a new command', async () => {
    setWidth(false);
    await start({ load_fleet: null });
    await userEvent.click(button(NOT_READY) as HTMLElement);
    await userEvent.click(await screen.findByRole('button', { name: 'Refresh fleet' }));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith('load_fleet', { refresh: true });
  });
});

describe('fetching', () => {
  it('makes one diagnose_node call per open and none for focusing other nodes', async () => {
    setWidth(true);
    const many = Array.from({ length: 10 }, (_, i) =>
      node(`i-00000000000000${String(i).padStart(2, '0')}`),
    );
    await start({}, [...rows(), ...many]);
    await userEvent.click(button(NOT_READY) as HTMLElement);
    await screen.findByRole('region', { name: /Why not reachable\?/ });
    for (const m of many) await userEvent.click(screen.getByText(m.id));
    await userEvent.click(screen.getByText(NOT_READY));
    expect(calls()).toHaveLength(1);
    expect(calls()[0]?.[1]).toEqual({ node_id: NOT_READY });
  });

  it('shows "Reading loaded data" while loading', async () => {
    setWidth(false);
    let release: (d: unknown) => void = () => {};
    await start({ diagnose_node: () => new Promise((r) => (release = r)) });
    await userEvent.click(button(NOT_READY) as HTMLElement);
    expect(await screen.findByText('Reading loaded data')).toBeInTheDocument();
    release(diagnosis(NOT_READY));
    await screen.findByRole('heading', { name: 'Not checked by this app' });
  });

  it('shows the user message as text on error, and Retry makes exactly one more call', async () => {
    setWidth(false);
    const err = {
      kind: 'Internal',
      user_message: 'Diagnosis failed <b>x</b>',
      detail_redacted: '',
      denied_action: null,
      recoverable: true,
    };
    await start({ diagnose_node: new Reject(err) });
    await userEvent.click(button(NOT_READY) as HTMLElement);
    expect(await screen.findByRole('alert')).toHaveTextContent('Diagnosis failed <b>x</b>');
    expect(document.querySelector('.diagnosis b')).toBeNull();
    expect(calls()).toHaveLength(1);
    mockBackend({ diagnose_node: (a: { node_id: string }) => diagnosis(a.node_id) });
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    await screen.findByRole('heading', { name: 'Not checked by this app' });
    expect(calls()).toHaveLength(1);
  });

  it('closes on a fleet reload and drops a late answer', async () => {
    setWidth(false);
    let release: (d: unknown) => void = () => {};
    await start({ diagnose_node: () => new Promise((r) => (release = r)) });
    await userEvent.click(button(NOT_READY) as HTMLElement);
    await screen.findByText('Reading loaded data');
    await emitBackendEvent('fleet_loaded', fleet(1, rows()));
    expect(screen.queryByRole('region', { name: /Why not reachable\?/ })).toBeNull();
    release(diagnosis(NOT_READY));
    await waitFor(() => expect(button(NOT_READY)).toHaveAttribute('aria-expanded', 'false'));
    expect(screen.queryByRole('region', { name: /Why not reachable\?/ })).toBeNull();
  });

  it('closes when the context changes', async () => {
    setWidth(false);
    await start();
    await userEvent.click(button(NOT_READY) as HTMLElement);
    await screen.findByRole('region', { name: /Why not reachable\?/ });
    await emitBackendEvent('context_changed', ctx({ generation: 2, account_id: '999988887777' }));
    expect(screen.queryByRole('region', { name: /Why not reachable\?/ })).toBeNull();
  });
});

describe('hostile text', () => {
  const hostile = '<img src=x onerror=alert(1)> <script>alert(1)</script>';
  const hostileDiagnosis = (id: string) => {
    const d = diagnosis(id);
    const first = d.findings[0];
    if (first === undefined) throw new Error('fixture');
    first.evidence = [{ label: 'label', value: hostile }];
    first.why_unknown = hostile;
    return d;
  };

  it('renders AWS-supplied evidence as text, not markup', async () => {
    setWidth(false);
    const { container } = await start({
      diagnose_node: (a: { node_id: string }) => hostileDiagnosis(a.node_id),
    });
    await userEvent.click(button(NOT_READY) as HTMLElement);
    const panel = await screen.findByRole('region', { name: /Why not reachable\?/ });
    expect(panel.textContent).toContain(hostile);
    expect(container.querySelector('img, script')).toBeNull();
  });

  it('also holds in the inspector copy', async () => {
    setWidth(true);
    const { container } = await start({
      diagnose_node: (a: { node_id: string }) => hostileDiagnosis(a.node_id),
    });
    await userEvent.click(button(NOT_READY) as HTMLElement);
    await screen.findAllByRole('region', { name: /Why not reachable\?/ });
    expect(container.querySelector('.inspector .diagnosis')?.textContent).toContain(hostile);
    expect(container.querySelector('img, script')).toBeNull();
  });
});

describe('accessibility and source rules', () => {
  it('has a labelled region, a heading, named buttons and no focusable control in the aria-hidden inspector', async () => {
    setWidth(true);
    const { container } = await start();
    await userEvent.click(button(NOT_READY) as HTMLElement);
    await screen.findAllByRole('region', { name: /Why not reachable\?/ });
    const panel = document.getElementById(
      button(NOT_READY)?.getAttribute('aria-controls') ?? 'none',
    );
    expect(panel?.querySelector('h3')?.textContent).toBe('Why not reachable?');
    for (const b of panel?.querySelectorAll('button') ?? []) {
      expect((b.textContent ?? '').trim()).not.toBe('');
    }
    expect(container.querySelector('.inspector .diagnosis button')).toBeNull();
    for (const dl of panel?.querySelectorAll('dl') ?? []) {
      expect(dl.querySelectorAll('dt').length).toBe(dl.querySelectorAll('dd').length);
    }
  });

  it('the component source has no window.open, innerHTML, eval or opener plugin', () => {
    expect(source).not.toMatch(
      /window\.open|dangerouslySetInnerHTML|innerHTML|eval\(|plugin-opener|plugin-shell/,
    );
  });
});
