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

describe('Tunnels running table', () => {
  it('hides an Ended tunnel and lets the user remove a Failed one', async () => {
    render(
      <Tunnels
        {...base}
        runs={[
          run({ run_id: 't-run-1', state: 'Ended' }),
          run({ run_id: 't-run-2', state: 'Failed(Launch)', detail: 'boom' }),
        ]}
      />,
    );
    expect(screen.queryByText('Stop tunnel t-run-1')).toBeNull();
    expect(screen.getByText('boom')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Remove tunnel t-run-2' }));
    expect(screen.queryByText('boom')).toBeNull();
  });
  it('tests the connection and shows nc and curl text with the hint', async () => {
    const testTunnel = vi.fn().mockResolvedValue({
      ok: true,
      millis: 3,
      address: '127.0.0.1:8081',
      http_status: null,
      message: 'TCP connect succeeded.',
    });
    render(
      <Tunnels
        {...base}
        testTunnel={testTunnel}
        runs={[run({ local_port: 8081, remote_port: 8080 })]}
      />,
    );
    expect(screen.getByText('nc -vz localhost 8081')).toBeInTheDocument();
    expect(screen.getByText('curl -v http://localhost:8081/')).toBeInTheDocument();
    expect(screen.getByText(/separate arguments for nc/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Test connection' }));
    expect(testTunnel).toHaveBeenCalledWith('r1', false);
    expect(await screen.findByRole('status')).toHaveTextContent('OK 127.0.0.1:8081 in 3 ms');
  });
});
describe('Open in browser', () => {
  it('sends only the run id of a Ready tunnel and is disabled otherwise', async () => {
    const open = vi.fn().mockResolvedValue(undefined);
    const { rerender } = render(
      <Tunnels {...base} runs={[run({ remote_port: 8080 })]} openInBrowser={open} />,
    );
    const btn = screen.getByRole('button', { name: 'Open in browser' });
    expect(btn).toHaveAttribute('title', 'http://localhost:2222/');
    await userEvent.click(btn);
    expect(open).toHaveBeenCalledWith('r1');
    rerender(<Tunnels {...base} runs={[run({ state: 'Starting' })]} openInBrowser={open} />);
    expect(screen.getByRole('button', { name: 'Open in browser' })).toBeDisabled();
  });
  it('shows an error when the browser cannot be opened', async () => {
    const open = vi.fn().mockRejectedValue(new Error('x'));
    render(<Tunnels {...base} runs={[run({})]} openInBrowser={open} />);
    await userEvent.click(screen.getByRole('button', { name: 'Open in browser' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('could not be opened');
  });
});
