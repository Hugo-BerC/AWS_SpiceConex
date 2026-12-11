import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { RunDto } from '../generated/RunDto';
import { Tunnels } from './Tunnels';

const run = (over: Partial<RunDto>): RunDto => ({
  run_id: 'r1',
  kind: 'tunnel',
  node_id: 'i-0123456789abcdef0',
  state: 'Ready',
  local_port: 2222,
  remote_host: null,
  remote_port: 22,
  session_id: null,
  detail: null,
  profile: 'p',
  account_id: '123456789012',
  region: 'eu-west-1',
  production: false,
  ...over,
});
const base = {
  fleet: null,
  favourites: [],
  blockedReason: null,
  onOpen: vi.fn(),
  onStop: vi.fn(),
  onSaveFavourite: vi.fn(),
  onDeleteFavourite: vi.fn(),
};

describe('Tunnels presets', () => {
  it('fills the form for SSH and RDP and uses onOpen only on Start', async () => {
    const onOpen = vi.fn();
    const fleet = {
      rows: [{ id: 'i-0123456789abcdef0', name: 'web' }],
    } as unknown as Parameters<typeof Tunnels>[0]['fleet'];
    render(<Tunnels {...base} fleet={fleet} runs={[]} onOpen={onOpen} />);
    await userEvent.click(screen.getByRole('button', { name: 'SSH preset (22)' }));
    expect(screen.getByLabelText('Remote port')).toHaveValue('22');
    expect(onOpen).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('button', { name: 'RDP preset (3389)' }));
    expect(screen.getByLabelText('Remote port')).toHaveValue('3389');
    await userEvent.click(screen.getByRole('button', { name: 'Start tunnel' }));
    expect(onOpen).toHaveBeenCalledWith({
      node_id: 'i-0123456789abcdef0',
      mode: 'Port',
      remote_host: null,
      remote_port: 3389,
      local_port: null,
    });
  });

  it('shows the ssh command only for a safe user and copies it', async () => {
    const write = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText: write },
      configurable: true,
    });
    render(<Tunnels {...base} runs={[run({})]} />);
    expect(screen.queryByText(/ssh -p/)).toBeNull();
    const input = screen.getByLabelText('SSH user');
    fireEvent.change(input, { target: { value: 'a;rm -rf' } });
    expect(screen.queryByText(/ssh -p/)).toBeNull();
    fireEvent.change(input, { target: { value: 'ec2-user' } });
    expect(screen.getByText('ssh -p 2222 ec2-user@127.0.0.1')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Copy ssh command' }));
    expect(write).toHaveBeenCalledWith('ssh -p 2222 ec2-user@127.0.0.1');
  });

  it('shows rdp address and mstsc line for a Ready 3389 tunnel, nothing while Starting', () => {
    const { rerender } = render(
      <Tunnels {...base} runs={[run({ remote_port: 3389, local_port: 13389 })]} />,
    );
    expect(screen.getByText('127.0.0.1:13389')).toBeInTheDocument();
    expect(screen.getByText('mstsc /v:127.0.0.1:13389')).toBeInTheDocument();
    rerender(<Tunnels {...base} runs={[run({ remote_port: 3389, state: 'Starting' })]} />);
    expect(screen.queryByText(/mstsc/)).toBeNull();
  });
});
