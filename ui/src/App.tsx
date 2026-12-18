import { Fragment, useCallback, useEffect, useReducer, useRef, useState } from 'react';
import { api, toAppError } from './api';
import { AkiraBike } from './components/AkiraBike';
import { AuditBanner } from './components/AuditBanner';
import { Automation } from './components/automation/Automation';
import { Commands } from './components/commands/Commands';
import { ConfirmDialog } from './components/ConfirmDialog';
import { ContextBar } from './components/ContextBar';
import { CreateConfigDialog } from './components/CreateConfigDialog';
import { ErrorList } from './components/DeniedNotice';
import { Containers } from './components/Containers';
import { Databases, type TunnelPrefill } from './components/Databases';
import { DiskPerformance } from './components/DiskPerformance';
import { DynamoDb, S3 } from './components/DataStores';
import { Ebs } from './components/Ebs';
import { Fleet } from './components/Fleet';
import type { EdgeApi } from './components/EdgePanels';
import type { InstanceDetailApi } from './components/InstanceDetail';
import { Inventory } from './components/inventory/Inventory';
import { HelpPanel } from './components/HelpPanel';
import { LogPanel } from './components/LogPanel';
import { Network } from './components/Network';
import { Storage } from './components/Storage';
import { MarkerNotice } from './components/MarkerNotice';
import { Preflight } from './components/Preflight';
import { QuitDialog } from './components/QuitDialog';
import { Settings } from './components/Settings';
import { Terminals } from './components/Terminals';
import { Tunnels } from './components/Tunnels';
import { subscribe } from './events';
import type { FavouriteDto } from './generated/FavouriteDto';
import type { OpenResultDto } from './generated/OpenResultDto';
import type { SettingsInput } from './generated/SettingsInput';
import type { TunnelRequest } from './generated/TunnelRequest';
import { connectBlockedReason, initialState, liveCount, reducer, type Tab } from './state';
import { matchesShortcut } from './shortcuts';
import { pushTerminalData } from './terminalBus';

// Navigation by area (B78). Every later module adds its screens to one of these groups.
const AREAS: { area: string; tabs: { id: Tab; label: string }[] }[] = [
  {
    area: 'Connect',
    tabs: [
      { id: 'fleet', label: 'Fleet' },
      { id: 'sessions', label: 'Sessions' },
      { id: 'tunnels', label: 'Tunnels' },
    ],
  },
  {
    area: 'Remote execution',
    tabs: [
      { id: 'commands', label: 'Commands' },
      { id: 'automation', label: 'Automation' },
    ],
  },
  {
    area: 'Databases',
    tabs: [
      { id: 'rds', label: 'RDS' },
      { id: 'aurora', label: 'Aurora' },
      { id: 'dynamodb', label: 'DynamoDB' },
    ],
  },
  {
    area: 'Storage',
    tabs: [
      { id: 'efs', label: 'EFS' },
      { id: 'fsx', label: 'FSx' },
      { id: 'ebs', label: 'EBS' },
      { id: 's3', label: 'S3' },
    ],
  },
  // One entry per service; each opens its own page.
  {
    area: 'Network',
    tabs: [
      { id: 'route53', label: 'Route 53' },
      { id: 'cloudfront', label: 'CloudFront' },
      { id: 'acm', label: 'ACM' },
    ],
  },
  {
    area: 'Containers',
    tabs: [
      { id: 'ecs', label: 'ECS' },
      { id: 'eks', label: 'EKS' },
    ],
  },
  { area: 'Inventory', tabs: [{ id: 'inventory', label: 'Inventory' }] },
  { area: 'Performance', tabs: [{ id: 'disks', label: 'Disk performance' }] },
];
const BOTTOM_TABS: { id: Tab; label: string }[] = [
  { id: 'preflight', label: 'Preflight' },
  { id: 'settings', label: 'Settings' },
];

/** Calls of the instance detail panel. A module constant, so the panel's effects keep their identity. */
const detailApi: InstanceDetailApi = {
  detail: api.getInstanceDetail,
  recommendations: api.getInstanceRecommendations,
  previewDashboard: api.previewDashboard,
  listVolumes: api.listVolumes,
  volumeSizing: api.getVolumeSizing,
  createDashboard: api.createDashboard,
  deleteDashboard: api.deleteDashboard,
};

/** CloudFront and ACM calls of the Network screen. */
const edgeApi: EdgeApi = {
  distributions: api.listCloudfrontDistributions,
  certificates: api.listAcmCertificates,
  certificate: api.getAcmCertificate,
};

export default function App() {
  const [s, dispatch] = useReducer(reducer, initialState);
  const [favourites, setFavourites] = useState<FavouriteDto[]>([]);

  const fail = useCallback((e: unknown) => dispatch({ type: 'error', error: toAppError(e) }), []);
  // A failed listing is kept in its own field, so it stays visible next to the dropdown.
  // One `profile_region` call per profile: the context bar and Inventory both preselect from it.
  // Cleared when the profiles are listed again, so a changed config file is read anew.
  const regions = useRef(new Map<string, Promise<string | null>>());
  const loadRegion = useCallback((profile: string) => {
    let answer = regions.current.get(profile);
    if (answer === undefined) {
      answer = api.profileRegion(profile);
      regions.current.set(profile, answer);
      answer.catch(() => regions.current.delete(profile));
    }
    return answer;
  }, []);
  const loadProfiles = useCallback(() => {
    regions.current.clear();
    api.listProfiles().then(
      (list) => dispatch({ type: 'profiles', list }),
      (e: unknown) => dispatch({ type: 'profiles_error', error: toAppError(e) }),
    );
  }, []);

  useEffect(() => {
    let off: (() => void) | undefined;
    let cancelled = false;
    void subscribe({
      contextChanged: (context) => dispatch({ type: 'context_changed', context }),
      fleetLoaded: (fleet) => dispatch({ type: 'fleet_loaded', fleet }),
      runStateChanged: (runs) => dispatch({ type: 'runs', runs }),
      terminalData: (e) => pushTerminalData(e.run_id, e.data),
      signinProgress: (e) =>
        dispatch({ type: 'signin', state: e.state === 'finished' ? 'selecting' : e.state }),
      warning: (text) => dispatch({ type: 'warning', text }),
      quitRequested: (runs) => dispatch({ type: 'quit', runs }),
    }).then((o) => {
      if (cancelled) o();
      else off = o;
    });
    loadProfiles();
    api.getSettings().then((settings) => dispatch({ type: 'settings', settings }), fail);
    api.preflight().then((report) => dispatch({ type: 'preflight', report }), fail);
    api.getAuditStatus().then((status) => dispatch({ type: 'audit', status }), fail);
    return () => {
      cancelled = true;
      off?.();
    };
  }, [fail, loadProfiles]);

  const [prefill, setPrefill] = useState<TunnelPrefill | null>(null);
  const [createConfig, setCreateConfig] = useState(false);
  const [showLog, setShowLog] = useState(false);
  const [showHelp, setShowHelp] = useState(false);
  const [dismissedNotices, setDismissedNotices] = useState<ReadonlySet<string>>(new Set());
  const [showDiag, setShowDiag] = useState(false);
  // Shortcuts come from the registry in shortcuts.ts (also shown in the Help panel).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (matchesShortcut(e, 'log')) {
        e.preventDefault();
        setShowLog((v) => !v);
      } else if (matchesShortcut(e, 'help')) {
        e.preventDefault();
        setShowHelp((v) => !v);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
  const reloadFavourites = useCallback(() => {
    api.listFavourites().then(setFavourites, fail);
  }, [fail]);

  useEffect(() => {
    if (s.context !== null) reloadFavourites();
  }, [s.context, reloadFavourites]);

  const applyOpen = (r: OpenResultDto, tab: Tab) => {
    if (r.confirmation !== null) dispatch({ type: 'confirmation', confirmation: r.confirmation });
    else {
      dispatch({ type: 'add_runs', runs: r.runs });
      dispatch({ type: 'tab', tab });
      if (r.runs[0] !== undefined) dispatch({ type: 'active_run', runId: r.runs[0].run_id });
    }
    if (r.warning !== null) dispatch({ type: 'warning', text: r.warning });
  };

  // Commands and Automation pick nodes from the fleet: when it is not loaded yet for this context,
  // opening either screen loads it (the same fleet store the Fleet screen fills).
  const fleetAsked = useRef<number | null>(null);
  useEffect(() => {
    if (s.context === null || s.fleet !== null) return;
    if (s.tab !== 'commands' && s.tab !== 'automation' && s.tab !== 'ebs') return;
    if (fleetAsked.current === s.context.generation) return;
    fleetAsked.current = s.context.generation;
    const screen = s.tab;
    api.loadFleet(false).then((f) => {
      if (f === null) return;
      dispatch({ type: 'fleet_loaded', fleet: f });
      // The EBS page only uses the fleet for instance names: no picker line.
      if (screen === 'ebs') return;
      const managed = f.rows.filter((r) => r.managed).length;
      const online = f.rows.filter((r) => r.managed && r.readiness === 'Ready').length;
      Promise.resolve()
        .then(() => api.logPicker(screen, 'loaded-on-open', f.rows.length, managed, online))
        .catch(() => undefined);
    }, fail);
  }, [s.tab, s.context, s.fleet, fail]);
  // Automation makes no AWS call until its screen is opened for the current context.
  const generation = s.context?.generation ?? 0;
  const [autoGen, setAutoGen] = useState<number | null>(null);
  if (s.tab === 'automation' && autoGen !== generation) setAutoGen(generation);
  // Collapsed sidebar groups are a display preference saved in the settings. The local copy makes
  // the click immediate. A failed save is reported like any other error.
  const [collapsedLocal, setCollapsedLocal] = useState<string[] | null>(null);
  const collapsed = collapsedLocal ?? s.settings?.collapsed_groups ?? [];
  // Opening a screen from code (not by a click in the rail) opens its group again, so the screen
  // is never hidden. The user can collapse any group at any time, including the active one.
  const [autoOpen, setAutoOpen] = useState<string | null>(null);
  const [seenTab, setSeenTab] = useState(s.tab);
  if (seenTab !== s.tab) {
    setSeenTab(s.tab);
    setAutoOpen(AREAS.find((g) => g.tabs.some((t) => t.id === s.tab))?.area ?? null);
  }
  const toggleGroup = (area: string, open: boolean) => {
    const next = open
      ? [...collapsed.filter((a) => a !== area), area]
      : collapsed.filter((a) => a !== area);
    setAutoOpen(null);
    setCollapsedLocal(next);
    api.setCollapsedGroups(next).catch(fail);
  };
  const blocked = connectBlockedReason(s);
  const demo = s.settings?.demo_enabled === true || s.context?.demo === true;
  const counts: Partial<Record<Tab, number>> = {
    sessions: liveCount(s.runs, 'session'),
    tunnels: liveCount(s.runs, 'tunnel'),
  };
  const railButton = (t: { id: Tab; label: string }) => {
    const n = counts[t.id] ?? 0;
    const countId = `rail-count-${t.id}`;
    return (
      <Fragment key={t.id}>
        <button
          type="button"
          aria-current={s.tab === t.id ? 'page' : undefined}
          aria-describedby={n > 0 ? countId : undefined}
          onClick={() => dispatch({ type: 'tab', tab: t.id })}
        >
          {t.label}
          {n > 0 && (
            <span className="badge" aria-hidden="true">
              {n}
            </span>
          )}
        </button>
        {n > 0 && (
          <span className="sr-only" id={countId}>
            {n} running
          </span>
        )}
      </Fragment>
    );
  };
  // The same text twice is shown once. A dismissed text stays hidden until the app restarts or
  // the user restores it in Help. New text (a new cause) shows again.
  const visibleWarnings = [...new Set(s.warnings)].filter((w) => !dismissedNotices.has(w));
  return (
    <div className={s.context?.production === true ? 'app is-production' : 'app'}>
      <div className="top">
        {demo && (
          <div className="banner demo" role="status">
            DEMO MODE: synthetic data, no AWS connection is made
          </div>
        )}
        {s.audit !== null && !s.audit.ok && (
          <AuditBanner
            status={s.audit}
            onArchive={() =>
              api.archiveAuditLog().then((status) => dispatch({ type: 'audit', status }), fail)
            }
          />
        )}
        <ContextBar
          context={s.context}
          profiles={s.profiles}
          discovery={s.discovery}
          signInPending={s.signIn !== null}
          signInState={s.signIn}
          loadDiagnostics={api.getDiagnostics}
          showDiagnostics={showDiag}
          onCloseDiagnostics={() => setShowDiag(false)}
          profilesError={s.profilesError}
          onReloadProfiles={loadProfiles}
          onSelect={(profile, region) => {
            api
              .selectContext(profile, region)
              .catch(fail)
              .finally(() => dispatch({ type: 'signin', state: null }));
          }}
          onSignIn={(profile) =>
            api.signIn(profile).then(
              () => true,
              (e: unknown) => {
                fail(e);
                return false;
              },
            )
          }
          onCancelSignIn={() => {
            api.stop('sign-in').catch(fail);
          }}
          loadRegion={loadRegion}
          onCreateConfig={() => setCreateConfig(true)}
          notice={
            <MarkerNotice
              patternsEmpty={s.settings?.patterns_empty === true}
              onOpenSettings={() => dispatch({ type: 'tab', tab: 'settings' })}
            />
          }
        />
        {visibleWarnings.length > 0 && (
          <section className="warnings" aria-label="Warnings">
            {visibleWarnings.map((w) => (
              <p key={w} role="status">
                <span>{w}</span>{' '}
                <button
                  type="button"
                  className="notice-close"
                  aria-label={`Dismiss notice: ${w}`}
                  onClick={() => setDismissedNotices((d) => new Set([...d, w]))}
                >
                  ×
                </button>
              </p>
            ))}
          </section>
        )}
        <ErrorList errors={s.errors} onDismiss={() => dispatch({ type: 'dismiss_errors' })} />
      </div>
      <div className="body">
        <nav aria-label="Screens" className="rail">
          {AREAS.map((g) => {
            const open = !collapsed.includes(g.area) || autoOpen === g.area;
            const activeTab = g.tabs.find((t) => t.id === s.tab);
            const bodyId = `rail-group-${g.area.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
            return (
              <div key={g.area} role="group" aria-label={g.area} className="rail-group">
                <button
                  type="button"
                  className="rail-area-toggle"
                  data-active={!open && activeTab !== undefined ? 'true' : undefined}
                  aria-label={`${g.area} group`}
                  aria-description={
                    !open && activeTab !== undefined ? `${activeTab.label} is open` : undefined
                  }
                  aria-expanded={open}
                  aria-controls={bodyId}
                  onClick={() => toggleGroup(g.area, open)}
                >
                  <span aria-hidden="true">{g.area}</span>
                  {!open && activeTab !== undefined && (
                    <span className="rail-active-label" aria-hidden="true">
                      {activeTab.label}
                    </span>
                  )}
                  <span className="chevron" aria-hidden="true">
                    ▾
                  </span>
                </button>
                <div id={bodyId} className="rail-group-body" hidden={!open}>
                  {g.tabs.map(railButton)}
                </div>
              </div>
            );
          })}
          <span className="rail-gap" />
          {BOTTOM_TABS.map(railButton)}
          <button
            type="button"
            className="rail-help"
            aria-haspopup="dialog"
            aria-expanded={showHelp}
            onClick={() => setShowHelp(true)}
          >
            Help
          </button>
          <AkiraBike />
        </nav>
        <main>
          {s.tab === 'fleet' && (
            <Fleet
              fleet={s.fleet}
              selection={s.selection}
              blockedReason={blocked}
              onSelect={(ids) => dispatch({ type: 'select', ids })}
              onDiagnose={api.diagnoseNode}
              context={s.context}
              detailApi={detailApi}
              onLoad={(refresh) => {
                api
                  .loadFleet(refresh)
                  .then((f) => {
                    if (f !== null) dispatch({ type: 'fleet_loaded', fleet: f });
                  })
                  .catch(fail);
              }}
              onOpenSessions={() => {
                api.openSession(s.selection, null).then((r) => applyOpen(r, 'sessions'), fail);
              }}
            />
          )}
          {(s.tab === 'rds' || s.tab === 'aurora') && (
            <Databases
              key={`-${s.context?.generation ?? 0}`}
              family={s.tab === 'aurora' ? 'Aurora' : 'Rds'}
              context={s.context}
              onList={api.listDatabases}
              onTunnel={(p) => {
                setPrefill(p);
                dispatch({ type: 'tab', tab: 'tunnels' });
              }}
            />
          )}
          {(s.tab === 'ecs' || s.tab === 'eks') && (
            <Containers
              key={`-${s.context?.generation ?? 0}`}
              part={s.tab}
              context={s.context}
              onEcsClusters={api.listEcsClusters}
              onEcsServices={api.listEcsServices}
              onEcsTasks={api.listEcsTasks}
              onEksClusters={api.listEksClusters}
              onEksDetail={api.getEksDetail}
            />
          )}
          {(s.tab === 'route53' || s.tab === 'cloudfront' || s.tab === 'acm') && (
            <Network
              key={`-${s.context?.generation ?? 0}`}
              part={s.tab}
              context={s.context}
              onZones={api.listDnsZones}
              onZoneDetail={api.getDnsZoneDetail}
              onRegional={api.listDnsRegional}
              edge={edgeApi}
            />
          )}
          {(s.tab === 'efs' || s.tab === 'fsx') && (
            <Storage
              key={`-${s.context?.generation ?? 0}`}
              service={s.tab === 'efs' ? 'EFS' : 'FSx'}
              context={s.context}
              onList={api.listStorage}
              onDetail={api.getStorageDetail}
            />
          )}
          {s.tab === 'dynamodb' && (
            <DynamoDb
              key={s.context?.generation ?? 0}
              context={s.context}
              onList={api.listDynamodbTables}
              onDetail={api.getDynamodbTable}
            />
          )}
          {s.tab === 's3' && (
            <S3
              key={s.context?.generation ?? 0}
              context={s.context}
              onList={api.listS3Buckets}
              onDetail={api.getS3Bucket}
            />
          )}
          {s.tab === 'ebs' && (
            <Ebs
              key={s.context?.generation ?? 0}
              context={s.context}
              fleet={s.fleet}
              onList={api.listEbsVolumes}
              onPreviewDashboard={api.previewVolumeDashboard}
              onCreateDashboard={api.createVolumeDashboard}
            />
          )}
          {/* Kept mounted so its own context and loaded rows survive a screen change. */}
          <div className="inv-host" hidden={s.tab !== 'inventory'}>
            <Inventory profiles={s.profiles} api={api} loadRegion={loadRegion} />
          </div>
          {s.tab === 'disks' && (
            <DiskPerformance
              key={s.context?.generation ?? 0}
              context={s.context}
              onImport={api.importDiskCsv}
            />
          )}
          {s.tab === 'sessions' && (
            <Terminals
              runs={s.runs}
              names={s.names}
              activeRun={s.activeRun}
              onActivate={(runId) => dispatch({ type: 'active_run', runId })}
              onStop={(runId) => {
                api.stop(runId).catch(fail);
              }}
              onError={fail}
            />
          )}
          {s.tab === 'tunnels' && (
            <Tunnels
              prefill={prefill}
              names={s.names}
              onPrefillUsed={() => setPrefill(null)}
              fleet={s.fleet}
              runs={s.runs}
              favourites={s.context === null ? [] : favourites}
              blockedReason={blocked}
              onOpen={(r: TunnelRequest) => {
                api.openTunnel(r).then((res) => applyOpen(res, 'tunnels'), fail);
              }}
              onStop={(runId) => {
                api.stop(runId).catch(fail);
              }}
              onSaveFavourite={(name, r) => {
                api.saveFavourite(name, r).then(reloadFavourites, fail);
              }}
              onDeleteFavourite={(name) => {
                api.deleteFavourite(name).then(reloadFavourites, fail);
              }}
            />
          )}
          {s.tab === 'commands' && (
            <Commands
              key={s.context?.generation ?? 0}
              context={s.context}
              fleet={s.fleet}
              exec={s.exec}
              dispatch={dispatch}
            />
          )}
          {/* Mounted once opened for this context and then kept, so a plan or a monitored
              execution survives a screen change. A context change clears it. */}
          {autoGen === generation && (
            <div className="auto-host" hidden={s.tab !== 'automation'}>
              <Automation
                key={generation}
                context={s.context}
                fleet={s.fleet}
                api={api}
                onOpenPatchInCommands={() => {
                  dispatch({ type: 'exec_choice', choice: 'patch' });
                  dispatch({ type: 'tab', tab: 'commands' });
                }}
              />
            </div>
          )}
          {s.tab === 'preflight' && (
            <Preflight
              report={s.preflight}
              onRecheck={() => {
                api.preflight().then((report) => dispatch({ type: 'preflight', report }), fail);
              }}
            />
          )}
          {s.tab === 'settings' && (
            <Settings
              settings={s.settings}
              onSave={(input: SettingsInput) => {
                api
                  .setSettings(input)
                  .then((settings) => dispatch({ type: 'settings', settings }), fail);
              }}
            />
          )}
        </main>
      </div>
      {s.confirmation !== null && (
        <ConfirmDialog
          confirmation={s.confirmation}
          onCancel={() => dispatch({ type: 'confirmation', confirmation: null })}
          onConfirm={(token) => {
            api.confirm(token).then((r) => {
              dispatch({ type: 'confirmation', confirmation: null });
              applyOpen(r, r.runs[0]?.kind === 'tunnel' ? 'tunnels' : 'sessions');
            }, fail);
          }}
        />
      )}
      {showHelp && (
        <HelpPanel
          onClose={() => setShowHelp(false)}
          onOpenDiagnostics={() => setShowDiag(true)}
          onRestoreNotices={() => setDismissedNotices(new Set())}
        />
      )}
      {showLog && <LogPanel read={api.readLog} onClose={() => setShowLog(false)} />}
      {createConfig && (
        <CreateConfigDialog
          onClose={() => setCreateConfig(false)}
          onWritten={() => {
            loadProfiles();
          }}
        />
      )}
      {s.quit !== null && (
        <QuitDialog
          runs={s.quit}
          onCancel={() => dispatch({ type: 'quit', runs: null })}
          onStopAll={() => {
            api.stopAll(true).catch(fail);
          }}
        />
      )}
    </div>
  );
}
