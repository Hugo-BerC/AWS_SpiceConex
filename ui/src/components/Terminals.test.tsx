import { render, screen } from '@testing-library/react';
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
});
