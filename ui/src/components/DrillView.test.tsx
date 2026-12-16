// The level stack: enter, back, breadcrumb, Esc, and the list keeping its state and scroll.
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { DrillView, useDrillPath, useDrillRefresh } from './DrillView';

function List({ onPick, onRefresh }: { onPick: (n: string) => void; onRefresh: () => void }) {
  const [q, setQ] = useState('');
  useDrillRefresh(onRefresh);
  return (
    <div>
      <label>
        Search
        <input value={q} onChange={(e) => setQ(e.target.value)} />
      </label>
      <button type="button" onClick={() => onPick('alpha')}>
        alpha
      </button>
    </div>
  );
}
function Detail({ name, onRefresh }: { name: string; onRefresh: () => void }) {
  useDrillRefresh(onRefresh);
  return <p>detail of {name}</p>;
}
function Harness({
  refreshList,
  refreshDetail,
}: {
  refreshList: () => void;
  refreshDetail: () => void;
}) {
  const drill = useDrillPath();
  const name = drill.path[0]?.key;
  return (
    <DrillView
      rootLabel="Things"
      drill={drill}
      levels={[
        <List key="l" onPick={(n) => drill.enter({ key: n, label: n })} onRefresh={refreshList} />,
        ...(name === undefined
          ? []
          : [<Detail key={name} name={name} onRefresh={refreshDetail} />]),
      ]}
    />
  );
}

describe('DrillView', () => {
  it('shows one level at a time and goes back with Back, the breadcrumb and Esc', async () => {
    const user = userEvent.setup();
    render(<Harness refreshList={vi.fn()} refreshDetail={vi.fn()} />);
    expect(screen.getByRole('button', { name: 'Back' })).toBeDisabled();
    await user.click(screen.getByRole('button', { name: 'alpha' }));
    expect(screen.getByText('detail of alpha')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'alpha' })).not.toBeInTheDocument();
    expect(screen.getByRole('navigation', { name: 'Breadcrumb' })).toHaveTextContent(
      /Things\s*alpha/,
    );
    await user.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByRole('button', { name: 'alpha' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'alpha' }));
    await user.click(screen.getByRole('button', { name: 'Things' }));
    expect(screen.getByRole('button', { name: 'alpha' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'alpha' }));
    await user.keyboard('{Escape}');
    expect(screen.getByRole('button', { name: 'alpha' })).toBeVisible();
    expect(screen.queryByText('detail of alpha')).not.toBeInTheDocument();
  });

  it('keeps the list search while a detail is open', async () => {
    const user = userEvent.setup();
    render(<Harness refreshList={vi.fn()} refreshDetail={vi.fn()} />);
    await user.type(screen.getByLabelText('Search'), 'abc');
    await user.click(screen.getByRole('button', { name: 'alpha' }));
    await user.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByLabelText('Search')).toHaveValue('abc');
  });

  it('does not go back on Esc typed in a field', async () => {
    const user = userEvent.setup();
    render(<Harness refreshList={vi.fn()} refreshDetail={vi.fn()} />);
    await user.click(screen.getByRole('button', { name: 'alpha' }));
    await user.click(screen.getByRole('button', { name: 'Back' }));
    await user.click(screen.getByLabelText('Search'));
    await user.keyboard('{Escape}');
    expect(screen.getByLabelText('Search')).toBeVisible();
  });

  it('runs the Refresh of the level on screen', async () => {
    const user = userEvent.setup();
    const refreshList = vi.fn();
    const refreshDetail = vi.fn();
    render(<Harness refreshList={refreshList} refreshDetail={refreshDetail} />);
    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    expect([refreshList.mock.calls.length, refreshDetail.mock.calls.length]).toEqual([1, 0]);
    await user.click(screen.getByRole('button', { name: 'alpha' }));
    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    expect([refreshList.mock.calls.length, refreshDetail.mock.calls.length]).toEqual([1, 1]);
  });
});
