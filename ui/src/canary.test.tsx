// M5 layer c: UI-side canaries. Hostile AWS text (names, tags, error messages, warnings, plugin
// detail) that carries seeded secret shapes and markup must render as inert text, and nothing
// the UI does with it (storage, console) may copy it. The backend redacts the secret shapes
// (crates/app/tests/canary_m5.rs); this file checks the other half: the UI never turns text
// into markup and never persists or logs it.
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from './App';
import { initialState } from './state';
import { ctx, emitBackendEvent, fleet, mockBackend, node, Reject, run } from './test-utils';

const AKID = 'AKIACANARY0000000001';
const SECRET = 'canary-secret-access-key-0001';
const TOKEN = 'canary-session-token-0001';
const CANARIES = [AKID, SECRET, TOKEN];
const markup = `<img src=x onerror=alert(1)><script>alert(2)</script>`;
const hostile = `${markup} ${AKID} SecretAccessKey=${SECRET} SessionToken=${TOKEN}`;

async function start(over: Record<string, unknown> = {}) {
  mockBackend(over);
  const view = render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('warning', 'ready');
  return view;
}

function spyConsole() {
  return (['log', 'info', 'warn', 'error', 'debug'] as const).map((m) =>
    vi.spyOn(console, m).mockImplementation(() => undefined),
  );
}

function consoleText(spies: ReturnType<typeof spyConsole>): string {
  return spies.map((s) => JSON.stringify(s.mock.calls)).join('');
}

function storageText(): string {
  const out: string[] = [];
  for (const store of [window.localStorage, window.sessionStorage]) {
    for (let i = 0; i < store.length; i += 1) {
      const key = store.key(i) ?? '';
      out.push(key, store.getItem(key) ?? '');
    }
  }
  return out.join('|');
}

afterEach(() => {
  vi.restoreAllMocks();
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe('canary: UI renders AWS text as text and keeps it out of storage and console', () => {
  it('canary_hostile_fleet_text_renders_as_text', async () => {
    const spies = spyConsole();
    const { container } = await start();
    await emitBackendEvent('context_changed', ctx({ principal_arn: hostile }));
    await emitBackendEvent(
      'fleet_loaded',
      fleet(1, [
        node('i-0000000000000001', {
          name: hostile,
          platform: hostile,
          agent_version: hostile,
          ip_address: hostile,
          tags: { [hostile]: hostile },
          not_ready_cause: hostile,
          cause_checklist: [hostile],
        }),
      ]),
    );
    await emitBackendEvent('run_state_changed', [
      run({ run_id: 't-run-1', kind: 'tunnel', state: 'Failed(EarlyExit)', detail: hostile }),
    ]);
    await emitBackendEvent('warning', hostile);
    expect(container.querySelector('img,script,iframe,object,embed')).toBeNull();
    expect(screen.getByRole('table').textContent).toContain(markup);
    await userEvent.click(screen.getByRole('button', { name: 'Tunnels' }));
    expect(container.querySelector('img,script,iframe,object,embed')).toBeNull();
    expect(storageText()).not.toMatch(/canary|AKIA/);
    expect(CANARIES.some((c) => consoleText(spies).includes(c))).toBe(false);
  });

  it('canary_error_dialog_text_is_not_html', async () => {
    const spies = spyConsole();
    const { container } = await start();
    await emitBackendEvent('context_changed', ctx());
    mockBackend({
      load_fleet: new Reject({
        kind: 'AccessDenied',
        user_message: hostile,
        detail_redacted: `action=ssm:StartSession; resource=${hostile}; ${hostile}`,
        denied_action: { action: 'ssm:StartSession', resource: hostile },
        recoverable: true,
      }),
    });
    await userEvent.click(screen.getByRole('button', { name: 'Load fleet' }));
    const list = await screen.findByRole('alert');
    expect(container.querySelector('img,script,iframe,object,embed')).toBeNull();
    expect(list.textContent).toContain(markup);
    expect(storageText()).not.toMatch(/canary|AKIA/);
    expect(CANARIES.some((c) => consoleText(spies).includes(c))).toBe(false);
  });

  it('canary_ui_state_holds_no_token_fields', () => {
    const keys = Object.keys(initialState).join(' ').toLowerCase();
    for (const forbidden of [
      'secret',
      'sessiontoken',
      'session_token',
      'tokenvalue',
      'token_value',
      'streamurl',
      'stream_url',
      'accesskey',
      'access_key',
      'credential',
    ]) {
      expect(keys).not.toContain(forbidden);
    }
  });
});
