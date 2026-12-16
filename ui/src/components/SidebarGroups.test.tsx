import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../App';
import { mockBackend, settings } from '../test-utils';

async function open(collapsed: string[] = []) {
  mockBackend({
    get_settings: settings({ collapsed_groups: collapsed }),
    execute_mode_status: { on: false, seconds_left: 0 },
  });
  render(<App />);
  return within(await screen.findByRole('navigation', { name: 'Screens' }));
}
const saved = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter((c) => c[0] === 'set_collapsed_groups')
    .map((c) => c[1]);

beforeEach(() => {
  vi.restoreAllMocks();
});

describe('collapsible sidebar groups', () => {
  it('starts expanded and shows the group heading as a button with aria-expanded', async () => {
    const nav = await open();
    const heading = nav.getByRole('button', { name: 'Remote execution group' });
    expect(heading).toHaveAttribute('aria-expanded', 'true');
    expect(nav.getByRole('button', { name: 'Commands' })).toBeVisible();
  });

  it('click toggles the group, hides its screens and saves the state', async () => {
    const nav = await open();
    await userEvent.click(nav.getByRole('button', { name: 'Remote execution group' }));
    expect(nav.getByRole('button', { name: 'Remote execution group' })).toHaveAttribute(
      'aria-expanded',
      'false',
    );
    expect(nav.queryByRole('button', { name: 'Commands' })).not.toBeInTheDocument();
    expect(saved()).toEqual([{ groups: ['Remote execution'] }]);
    await userEvent.click(nav.getByRole('button', { name: 'Remote execution group' }));
    expect(nav.getByRole('button', { name: 'Commands' })).toBeVisible();
    expect(saved()[1]).toEqual({ groups: [] });
  });

  it('Enter and Space toggle from the keyboard', async () => {
    const nav = await open();
    const heading = nav.getByRole('button', { name: 'Databases group' });
    heading.focus();
    await userEvent.keyboard('{Enter}');
    expect(heading).toHaveAttribute('aria-expanded', 'false');
    await userEvent.keyboard(' ');
    expect(heading).toHaveAttribute('aria-expanded', 'true');
  });

  it('starts with every saved group collapsed, the one of the open screen included', async () => {
    const nav = await open(['Connect', 'Storage']);
    expect(nav.getByRole('button', { name: 'Storage group' })).toHaveAttribute(
      'aria-expanded',
      'false',
    );
    expect(nav.getByRole('button', { name: 'Connect group' })).toHaveAttribute(
      'aria-expanded',
      'false',
    );
    expect(nav.queryByRole('button', { name: 'Fleet' })).not.toBeInTheDocument();
  });
  it('collapses the group of the open screen and keeps the active marker on its header', async () => {
    const nav = await open();
    await userEvent.click(nav.getByRole('button', { name: 'Commands' }));
    const heading = nav.getByRole('button', { name: 'Remote execution group' });
    expect(heading).not.toHaveAttribute('data-active');
    await userEvent.click(heading);
    expect(heading).toHaveAttribute('aria-expanded', 'false');
    expect(heading).toHaveAttribute('data-active', 'true');
    expect(heading).toHaveTextContent('Commands');
    expect(saved()).toEqual([{ groups: ['Remote execution'] }]);
    // The screen stays open and the other groups do not show the marker.
    expect(screen.getByRole('heading', { name: 'Commands' })).toBeInTheDocument();
    expect(nav.getByRole('button', { name: 'Connect group' })).not.toHaveAttribute('data-active');
    await userEvent.click(heading);
    expect(heading).toHaveAttribute('aria-expanded', 'true');
    expect(heading).not.toHaveAttribute('data-active');
    expect(nav.getByRole('button', { name: 'Commands' })).toHaveAttribute('aria-current', 'page');
  });

  it('lists each network, storage and container service as its own entry with its own page', async () => {
    const nav = await open();
    for (const [entry, heading] of [
      ['Route 53', 'Route 53'],
      ['CloudFront', 'CloudFront'],
      ['ACM', 'Certificate Manager (ACM)'],
      ['EFS', 'EFS'],
      ['FSx', 'FSx'],
      ['EBS', 'EBS'],
      ['S3', 'S3'],
      ['DynamoDB', 'DynamoDB'],
      ['ECS', 'ECS'],
      ['EKS', 'EKS'],
    ]) {
      await userEvent.click(nav.getByRole('button', { name: entry }));
      expect(screen.getByRole('heading', { name: heading })).toBeInTheDocument();
      expect(nav.getByRole('button', { name: entry })).toHaveAttribute('aria-current', 'page');
    }
  });
  it('keeps the Help button at the bottom', async () => {
    const nav = await open(['Remote execution', 'Network']);
    expect(nav.getByRole('button', { name: 'Help' })).toBeVisible();
  });
});
