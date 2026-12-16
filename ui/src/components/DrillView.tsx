import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react';

/** One step down from the list: the resource entered, and optionally the row it came from, so the
 * next level can show it without asking AWS again. */
export interface Crumb<T = unknown> {
  key: string;
  label: string;
  data?: T;
}

export interface DrillPath {
  path: Crumb[];
  enter: (c: Crumb) => void;
  back: () => void;
  /** Go to `depth` levels below the list: 0 is the list itself. */
  goTo: (depth: number) => void;
  reset: () => void;
}

/** The level stack of one drill-down area. Pure state: the list, its search, filters, sort and
 * scroll position live in the list component, which stays mounted while a deeper level shows. */
export function useDrillPath(): DrillPath {
  const [path, setPath] = useState<Crumb[]>([]);
  const enter = useCallback((c: Crumb) => setPath((p) => [...p, c]), []);
  const back = useCallback(() => setPath((p) => p.slice(0, -1)), []);
  const goTo = useCallback((depth: number) => setPath((p) => p.slice(0, Math.max(0, depth))), []);
  const reset = useCallback(() => setPath([]), []);
  return { path, enter, back, goTo, reset };
}

interface LevelCtx {
  depth: number;
  register: (depth: number, fn: (() => void) | null) => void;
}
const LevelContext = createContext<LevelCtx | null>(null);

/** Called by the list or detail of a level. The Refresh button of the header runs the function of
 * the level that is on screen. */
export function useDrillRefresh(fn: () => void): void {
  const ctx = useContext(LevelContext);
  const latest = useRef(fn);
  useEffect(() => {
    latest.current = fn;
  });
  useEffect(() => {
    if (ctx === null) return;
    ctx.register(ctx.depth, () => latest.current());
    return () => ctx.register(ctx.depth, null);
  }, [ctx]);
}

interface Props {
  /** Name of the list level, the first breadcrumb segment (for example `Clusters`). */
  rootLabel: string;
  drill: DrillPath;
  /** One node per level, the list first. Only levels up to the depth reached are mounted. */
  levels: ReactNode[];
  /** Hides the Refresh button. */
  hideRefresh?: boolean;
  /** Refresh of a level that did not register one with `useDrillRefresh` (a list kept in the
   * parent component): called with the depth on screen. */
  onRefresh?: (depth: number) => void;
}

function Level({
  depth,
  register,
  children,
}: LevelCtx & {
  children: ReactNode;
}) {
  const value = useMemo(() => ({ depth, register }), [depth, register]);
  return <LevelContext.Provider value={value}>{children}</LevelContext.Provider>;
}

const TYPING = /^(INPUT|TEXTAREA|SELECT)$/;

/** The drill-down pattern: one level at a time at full width, a header with the breadcrumb, Back
 * and Refresh, Esc and the breadcrumb to go back, and one scroll container per level. */
export function DrillView({ rootLabel, drill, levels, hideRefresh = false, onRefresh }: Props) {
  const { path, back, goTo } = drill;
  const top = Math.min(path.length, levels.length - 1);
  const refreshers = useRef(new Map<number, () => void>());
  const scroll = useRef(new Map<number, number>());
  const bodies = useRef(new Map<number, HTMLDivElement>());
  const [ctxValue] = useState(() => ({
    register: (depth: number, fn: (() => void) | null) => {
      if (fn === null) refreshers.current.delete(depth);
      else refreshers.current.set(depth, fn);
    },
  }));
  // Back to a level: put its scroll position back, and move focus into the level on a change.
  const previousTop = useRef(top);
  useLayoutEffect(() => {
    const el = bodies.current.get(top);
    if (el === undefined) return;
    el.scrollTop = scroll.current.get(top) ?? 0;
    if (previousTop.current !== top) el.focus({ preventScroll: true });
    previousTop.current = top;
  }, [top]);
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== 'Escape' || e.defaultPrevented || top === 0) return;
    const t = e.target as HTMLElement;
    if (TYPING.test(t.tagName) || t.closest('[role="dialog"], [role="listbox"]') !== null) return;
    e.preventDefault();
    back();
  };
  const labels = [rootLabel, ...path.map((c) => c.label)];
  return (
    <div className="drill-view" onKeyDown={onKeyDown}>
      <div className="drill-head">
        <button
          type="button"
          className="drill-back"
          disabled={top === 0}
          onClick={back}
          title="Back to the previous level (Esc)"
        >
          Back
        </button>
        {!hideRefresh && (
          <button
            type="button"
            onClick={() => (refreshers.current.get(top) ?? (() => onRefresh?.(top)))()}
          >
            Refresh
          </button>
        )}
        <nav aria-label="Breadcrumb" className="drill-crumbs">
          <ol>
            {labels.slice(0, top + 1).map((l, i) => (
              <li key={`${i}-${l}`}>
                {i < top ? (
                  <button type="button" className="link" onClick={() => goTo(i)}>
                    {l}
                  </button>
                ) : (
                  <span aria-current="page">{l}</span>
                )}
              </li>
            ))}
          </ol>
        </nav>
      </div>
      {levels.slice(0, top + 1).map((node, i) => (
        <div
          // The list keeps its place in the tree, so its filters and rows survive a visit below.
          key={i}
          className="drill-level"
          data-depth={i}
          hidden={i !== top}
          tabIndex={-1}
          aria-label={labels[i]}
          ref={(el) => {
            if (el === null) bodies.current.delete(i);
            else bodies.current.set(i, el);
          }}
          onScroll={(e) => scroll.current.set(i, e.currentTarget.scrollTop)}
        >
          <Level depth={i} register={ctxValue.register}>
            {node}
          </Level>
        </div>
      ))}
    </div>
  );
}
