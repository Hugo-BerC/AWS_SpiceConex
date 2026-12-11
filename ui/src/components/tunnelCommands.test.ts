import { describe, expect, it } from 'vitest';
import { isSafeUser, mstscCommand, rdpAddress, sshCommand } from './tunnelCommands';

describe('tunnel client commands', () => {
  it('builds the ssh command for a safe user', () => {
    expect(sshCommand(2222, 'ec2-user')).toBe('ssh -p 2222 ec2-user@127.0.0.1');
    expect(sshCommand(2222, 'a.b_c-1')).toBe('ssh -p 2222 a.b_c-1@127.0.0.1');
  });
  it('rejects unsafe or out-of-range user names', () => {
    for (const bad of ['', 'a b', 'a;b', 'a$(x)', 'a@b', '-x y', 'x'.repeat(33), 'ü']) {
      expect(isSafeUser(bad)).toBe(false);
      expect(sshCommand(1, bad)).toBeNull();
    }
    expect(isSafeUser('x'.repeat(32))).toBe(true);
  });
  it('builds the rdp address and mstsc line', () => {
    expect(rdpAddress(13389)).toBe('127.0.0.1:13389');
    expect(mstscCommand(13389)).toBe('mstsc /v:127.0.0.1:13389');
  });
});
