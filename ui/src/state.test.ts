import { describe, expect, it } from 'vitest';
import { connectBlockedReason, initialState, reducer } from './state';
import { ctx, fleet, node, okPreflight, run } from './test-utils';

describe('reducer', () => {
  it('context_changed clears everything that belongs to the old context', () => {
    let s = reducer(initialState, { type: 'context_changed', context: ctx() });
    s = reducer(s, { type: 'fleet_loaded', fleet: fleet(1, [node('i-1')]) });
    s = reducer(s, { type: 'select', ids: ['i-1'] });
    s = reducer(s, { type: 'runs', runs: [run()] });
    s = reducer(s, { type: 'active_run', runId: 's-run-1' });
    s = reducer(s, {
      type: 'error',
      error: {
        kind: 'x',
        user_message: 'm',
        detail_redacted: '',
        denied_action: null,
        recoverable: true,
      },
    });
    s = reducer(s, { type: 'context_changed', context: ctx({ generation: 2 }) });
    expect(s.fleet).toBeNull();
    expect(s.selection).toEqual([]);
    expect(s.runs).toEqual([]);
    expect(s.errors).toEqual([]);
    expect(s.activeRun).toBeNull();
    expect(s.confirmation).toBeNull();
  });

  it('drops a fleet of another generation and a fleet without a context', () => {
    expect(reducer(initialState, { type: 'fleet_loaded', fleet: fleet(1, []) }).fleet).toBeNull();
    const s = reducer(initialState, { type: 'context_changed', context: ctx({ generation: 3 }) });
    expect(reducer(s, { type: 'fleet_loaded', fleet: fleet(2, []) }).fleet).toBeNull();
    expect(reducer(s, { type: 'fleet_loaded', fleet: fleet(3, []) }).fleet).not.toBeNull();
  });

  it('keeps only the latest errors', () => {
    let s = initialState;
    for (let i = 0; i < 9; i++) {
      s = reducer(s, {
        type: 'error',
        error: {
          kind: 'x',
          user_message: `m${i}`,
          detail_redacted: '',
          denied_action: null,
          recoverable: true,
        },
      });
    }
    expect(s.errors).toHaveLength(5);
    expect(s.errors[0]?.user_message).toBe('m8');
  });
});

describe('connectBlockedReason', () => {
  it('blocks without a context, in read-only and on a failed preflight', () => {
    expect(connectBlockedReason(initialState)).toMatch(/context/);
    const withCtx = reducer(initialState, { type: 'context_changed', context: ctx() });
    expect(connectBlockedReason(withCtx)).toBeNull();
    const ro = reducer(initialState, {
      type: 'context_changed',
      context: ctx({ read_only: true }),
    });
    expect(connectBlockedReason(ro)).toMatch(/read-only/);
    const bad = reducer(withCtx, {
      type: 'preflight',
      report: { ...okPreflight, connect_allowed: false },
    });
    expect(connectBlockedReason(bad)).toMatch(/Preflight/);
  });
});
