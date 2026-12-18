import { act, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { resetTerminalBus, pushTerminalData } from '../terminalBus';
import { run } from '../test-utils';

const created: { options: Record<string, unknown>; addons: unknown[]; written: Uint8Array[] }[] =
  [];

vi.mock('@xterm/xterm', () => ({
  Terminal: class {
    options: Record<string, unknown>;
    addons: unknown[] = [];
    written: Uint8Array[] = [];
    constructor(options: Record<string, unknown>) {
      this.options = options;
      created.push(this);
    }
    loadAddon(a: unknown) {
      this.addons.push(a);
    }
    rows = 24;
    cols = 80;
    attachCustomKeyEventHandler() {}
    open() {}
    onData() {
      return { dispose() {} };
    }
    onResize() {
      return { dispose() {} };
    }
    write(b: Uint8Array) {
      this.written.push(b);
    }
    dispose() {}
  },
}));
vi.mock('@xterm/addon-fit', () => ({
  FitAddon: class FitAddon {
    fit() {}
  },
}));

import { TERMINAL_OPTIONS, Terminals } from './Terminals';

describe('Terminals', () => {
  beforeEach(() => {
    created.length = 0;
    resetTerminalBus();
  });

  it('builds xterm with links, proposed API and clipboard features off', () => {
    render(
      <Terminals
        runs={[run()]}
        activeRun="s-run-1"
        onActivate={vi.fn()}
        onStop={vi.fn()}
        onError={vi.fn()}
      />,
    );
    expect(created).toHaveLength(1);
    const t = created[0];
    expect(t?.options.allowProposedApi).toBe(false);
    expect(t?.options.linkHandler).toBeNull();
    expect(t?.options).toEqual({ ...TERMINAL_OPTIONS });
    // Only the fit addon is loaded: no web-links addon, no clipboard addon.
    expect(t?.addons).toHaveLength(1);
    expect((t?.addons[0] as { constructor: { name: string } }).constructor.name).toBe('FitAddon');
  });

  it('writes bytes that arrived before the tab, and later ones, to the terminal only', () => {
    pushTerminalData('s-run-1', btoa('early'));
    render(
      <Terminals
        runs={[run()]}
        activeRun="s-run-1"
        onActivate={vi.fn()}
        onStop={vi.fn()}
        onError={vi.fn()}
      />,
    );
    pushTerminalData('s-run-1', btoa('\u001b[2Jlater'));
    const text = created[0]?.written.map((b) => new TextDecoder().decode(b)).join('');
    expect(text).toBe('early\u001b[2Jlater');
    // Terminal bytes never become page text.
    expect(document.body.textContent).not.toContain('later');
  });

  it('lists sessions with a stop button and no tab for tunnels', () => {
    const onStop = vi.fn();
    render(
      <Terminals
        runs={[run(), run({ run_id: 't-run-1', kind: 'tunnel' })]}
        activeRun={null}
        onActivate={vi.fn()}
        onStop={onStop}
        onError={vi.fn()}
      />,
    );
    expect(screen.getAllByRole('tab')).toHaveLength(1);
    screen.getByRole('button', { name: /Stop i-0123456789abcdef0/ }).click();
    expect(onStop).toHaveBeenCalledWith('s-run-1');
  });
  const props = (onStop: () => void) => ({
    activeRun: 's-run-1',
    onActivate: vi.fn(),
    onStop,
    onError: vi.fn(),
  });
  it('X stops an active session and removes the tab once it is Ended', () => {
    const onStop = vi.fn();
    const active = run({ state: 'Active' });
    const { rerender } = render(<Terminals runs={[active]} {...props(onStop)} />);
    act(() => screen.getByRole('button', { name: 'Close session i-0123456789abcdef0' }).click());
    expect(onStop).toHaveBeenCalledWith('s-run-1');
    expect(screen.getAllByRole('tab')).toHaveLength(1);
    rerender(<Terminals runs={[run({ state: 'Ended' })]} {...props(onStop)} />);
    expect(screen.queryAllByRole('tab')).toHaveLength(0);
  });
  it('Stop closes the tab once the session has ended', () => {
    const onStop = vi.fn();
    const { rerender } = render(<Terminals runs={[run({ state: 'Active' })]} {...props(onStop)} />);
    act(() => screen.getByRole('button', { name: /Stop i-0123456789abcdef0/ }).click());
    expect(onStop).toHaveBeenCalledTimes(1);
    rerender(<Terminals runs={[run({ state: 'Failed(Terminate)' })]} {...props(onStop)} />);
    expect(screen.queryAllByRole('tab')).toHaveLength(0);
  });
  it('X on a failed session only removes the tab', () => {
    const onStop = vi.fn();
    render(<Terminals runs={[run({ state: 'Failed(EarlyExit)' })]} {...props(onStop)} />);
    expect(screen.getAllByRole('tab')).toHaveLength(1);
    act(() => screen.getByRole('button', { name: /Close session/ }).click());
    expect(onStop).not.toHaveBeenCalled();
    expect(screen.queryAllByRole('tab')).toHaveLength(0);
  });
  it('an Ended session leaves the list and its tab closes by itself (exit, plugin death, stop)', () => {
    const onStop = vi.fn();
    const { rerender } = render(<Terminals runs={[run({ state: 'Active' })]} {...props(onStop)} />);
    expect(screen.getAllByRole('tab')).toHaveLength(1);
    rerender(<Terminals runs={[run({ state: 'Ended' })]} {...props(onStop)} />);
    expect(screen.queryAllByRole('tab')).toHaveLength(0);
    expect(screen.queryByRole('button', { name: /Stop i-0123456789abcdef0/ })).toBeNull();
    expect(screen.getByText(/No sessions/)).toBeInTheDocument();
  });
  it('a Failed session stays with its error until it is closed', () => {
    render(<Terminals runs={[run({ state: 'Failed(Launch)' })]} {...props(vi.fn())} />);
    expect(screen.getAllByRole('tab')).toHaveLength(1);
    expect(screen.getAllByText(/Failed\(Launch\)/).length).toBeGreaterThan(0);
  });
});

describe('Terminals session list collapse', () => {
  it('collapses with the button and Ctrl+B, and keeps the terminal mounted', () => {
    localStorage.removeItem('spiceconex.sessions.collapsed');
    const { container } = render(
      <Terminals
        runs={[run()]}
        activeRun="s-run-1"
        onActivate={vi.fn()}
        onStop={vi.fn()}
        onError={vi.fn()}
      />,
    );
    const layout = container.querySelector('.sessions-layout');
    expect(layout).not.toHaveClass('collapsed');
    fireEvent.click(screen.getByRole('button', { name: 'Collapse session list' }));
    expect(layout).toHaveClass('collapsed');
    expect(localStorage.getItem('spiceconex.sessions.collapsed')).toBe('1');
    expect(screen.getByTestId('terminal-s-run-1')).toBeInTheDocument();
    fireEvent.keyDown(window, { key: 'b', ctrlKey: true });
    expect(layout).not.toHaveClass('collapsed');
  });
});

describe('Terminals names', () => {
  it('shows the Name tag as the label with the ID in the tooltip, in the tab, list and Stop button', () => {
    const names = { 'i-0123456789abcdef0': 'xcuamidas00011' };
    render(
      <Terminals
        runs={[run({ state: 'Active' })]}
        names={names}
        activeRun="s-run-1"
        onActivate={vi.fn()}
        onStop={vi.fn()}
        onError={vi.fn()}
      />,
    );
    const tab = screen.getByRole('tab');
    expect(tab).toHaveTextContent('xcuamidas00011 (Active)');
    expect(tab.getAttribute('title')).toContain('i-0123456789abcdef0 · ');
    expect(screen.getByRole('button', { name: 'Stop xcuamidas00011' })).toBeInTheDocument();
    expect(
      screen.getByRole('button', { name: 'Close session xcuamidas00011' }),
    ).toBeInTheDocument();
  });
});
