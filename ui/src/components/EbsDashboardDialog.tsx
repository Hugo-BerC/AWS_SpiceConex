import { useEffect, useRef, useState } from 'react';
import type { DashboardDto } from '../generated/DashboardDto';
import type { DashboardPreviewDto } from '../generated/DashboardPreviewDto';
import type { EbsVolumeDto } from '../generated/EbsVolumeDto';
import { errorText } from './InstanceDetail';
import { MAX_DASHBOARD_VOLUMES, planDashboards, planProblem, type DashMode } from './ebsModel';
interface Props {
  chosen: EbsVolumeDto[];
  /** The filter word the volumes came from, or `selection`. */
  labelHint: string;
  production: boolean;
  account: string;
  region: string;
  onPreview: (ids: string[], label: string, part: number) => Promise<DashboardPreviewDto>;
  onCreate: (ids: string[], label: string, part: number) => Promise<DashboardDto>;
  /** Called with every dashboard that was written, also when a later one failed. */
  onDone: (made: DashboardDto[], error: string | null) => void;
  onCancel: () => void;
  instanceName: (id: string) => string;
}
type Preview = { widgets: string[] } | { error: string } | null;
/** The dialog before anything is written: the dashboards that will be made, with their names,
 * volumes and widgets. Several dashboards are written one after the other, each audited by the
 * backend. Production adds a notice in text. Cancel never writes. */
export function DashboardDialog(p: Props) {
  const [mode, setMode] = useState<DashMode>('split');
  const [previews, setPreviews] = useState<Record<string, Preview>>({});
  const [busy, setBusy] = useState(false);
  const cancel = useRef<HTMLButtonElement>(null);
  const items = planDashboards(p.chosen, mode, p.labelHint);
  const problem = planProblem(items);
  const key = items.map((i) => i.name + i.volumeIds.join()).join('|');
  useEffect(() => {
    cancel.current?.focus();
  }, []);
  useEffect(() => {
    let alive = true;
    for (const item of planDashboards(p.chosen, mode, p.labelHint)) {
      if (item.part > 99) continue;
      p.onPreview(item.volumeIds, item.label, item.part).then(
        (d) => {
          if (alive) setPreviews((old) => ({ ...old, [item.name]: { widgets: d.widgets } }));
        },
        (e: unknown) => {
          if (alive) setPreviews((old) => ({ ...old, [item.name]: { error: errorText(e) } }));
        },
      );
    }
    return () => {
      alive = false;
    };
    // The preview reads again when the plan changes, not when the parent re-renders.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  const create = async () => {
    setBusy(true);
    const made: DashboardDto[] = [];
    let error: string | null = null;
    for (const item of items) {
      try {
        made.push(await p.onCreate(item.volumeIds, item.label, item.part));
      } catch (e) {
        error = `${item.name}: ${errorText(e)}`;
        break;
      }
    }
    p.onDone(made, error);
  };
  const volumeName = (id: string) => p.chosen.find((v) => v.id === id)?.name ?? '';
  return (
    <div
      role="alertdialog"
      aria-label="Confirm dashboard"
      aria-modal="false"
      className="dash-dialog warnbox"
    >
      <h3>Dashboards to create</h3>
      {p.production && (
        <p>
          PRODUCTION: this writes{' '}
          {items.length === 1 ? 'a CloudWatch dashboard' : 'CloudWatch dashboards'} in account{' '}
          {p.account}, {p.region}.
        </p>
      )}
      <p className="note">
        {p.chosen.length} volumes. A dashboard holds {MAX_DASHBOARD_VOLUMES} volumes at most. A
        dashboard with the same name is replaced.
      </p>
      <fieldset className="dash-mode">
        <legend>How to group the volumes</legend>
        <label className="inline">
          <input
            type="radio"
            name="dash-mode"
            checked={mode === 'split'}
            onChange={() => setMode('split')}
          />
          One dashboard, split in parts of 20
        </label>
        <label className="inline">
          <input
            type="radio"
            name="dash-mode"
            checked={mode === 'per-instance'}
            onChange={() => setMode('per-instance')}
          />
          One dashboard per instance
        </label>
      </fieldset>
      {problem !== null && <p role="alert">{problem}</p>}
      <ol className="dash-items" aria-label="Dashboards">
        {items.map((item) => {
          const pv = previews[item.name] ?? null;
          return (
            <li key={item.name}>
              <p>
                <strong className="mono">{item.name}</strong>, {item.volumeIds.length} volumes
                {item.label.startsWith('i-') && <>, instance {p.instanceName(item.label)}</>}
              </p>
              <details>
                <summary>
                  Volumes
                  {pv !== null && 'widgets' in pv ? `, ${pv.widgets.length} widgets` : ''}
                </summary>
                <ul className="dash-volumes">
                  {item.volumeIds.map((id) => (
                    <li key={id} className="mono">
                      {id} {volumeName(id)}
                    </li>
                  ))}
                </ul>
                {pv === null && <p className="note">Reading the widgets…</p>}
                {pv !== null && 'error' in pv && <p role="alert">{pv.error}</p>}
                {pv !== null && 'widgets' in pv && (
                  <ul className="dash-widgets" aria-label={`Widgets of ${item.name}`}>
                    {pv.widgets.map((w, i) => (
                      <li key={`${w}-${i}`}>{w}</li>
                    ))}
                  </ul>
                )}
              </details>
            </li>
          );
        })}
      </ol>
      <div className="form-actions">
        <button type="button" ref={cancel} onClick={p.onCancel} disabled={busy}>
          Cancel
        </button>
        <button
          type="button"
          className="primary"
          disabled={busy || problem !== null}
          onClick={() => {
            void create();
          }}
        >
          {items.length === 1 ? 'Create dashboard' : `Create ${items.length} dashboards`}
        </button>
      </div>
    </div>
  );
}
