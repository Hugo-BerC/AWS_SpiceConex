import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import App from './App';
import { ctx, emitBackendEvent, fleet, mockBackend, node, run } from './test-utils';
async function start(over: Record<string, unknown> = {}) {
  mockBackend(over);
  render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('warning', 'ready');
}
describe('M5 criteria map, layer A gaps', () => {
  it('ui_context_bar_renders', async () => {
    await start();
    await emitBackendEvent('context_changed', ctx());
    expect(screen.getByTestId('ctx-account')).toHaveTextContent('123456789012');
    expect(screen.getByTestId('ctx-region')).toHaveTextContent('us-east-1');
    expect(screen.getByTestId('ctx-account')).toHaveAttribute(
      'title',
      'arn:aws:sts::123456789012:assumed-role/Dev/alice',
    );
    expect(screen.queryByTestId('ctx-principal')).toBeNull();
  });
  it('privileged local port warning from the backend is shown as text without elevation', async () => {
    const warning = 'local port 80 is below 1024 and may need privileges; the app does not elevate';
    await start({
      open_tunnel: {
        runs: [run({ run_id: 't-run-1', kind: 'tunnel', local_port: 80 })],
        confirmation: null,
        warning,
      },
    });
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000001')]));
    await userEvent.click(screen.getByRole('button', { name: 'Tunnels' }));
    await userEvent.type(screen.getByLabelText('Remote port'), '5432');
    await userEvent.type(screen.getByLabelText(/Local port/), '80');
    await userEvent.click(screen.getByRole('button', { name: 'Start tunnel' }));
    const box = await screen.findByRole('region', { name: 'Warnings' });
    expect(within(box).getByText(warning)).toBeInTheDocument();
  });
});
