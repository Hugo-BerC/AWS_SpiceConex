import { useEffect, useRef, useState } from 'react';

/** Characters of the rain: half-width katakana-like glyphs and digits. Decoration only. */
export const RAIN_GLYPHS = 'ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾖﾗﾘﾙﾚﾛﾜﾝ0123456789';
/** Head glyph first (near white), then the trail: three greens fading to dark. */
export const RAIN_COLORS = ['#eafff0', '#00ff66', '#00b84a', '#007a33'] as const;
const CELL = 18;
const STEP_MS = 55;
/** Never faster than this many frames per second. */
export const MAX_FPS = 30;

/** The rain runs only for the Matrix skin, with no reduced-motion request from the system or from
 * the Appearance setting. */
export function rainActive(root: HTMLElement, systemReduce: boolean): boolean {
  return (
    root.classList.contains('theme-matrix') &&
    !root.classList.contains('reduce-motion') &&
    !systemReduce
  );
}

/** Digital rain on a canvas behind the content: low opacity, 20 steps a second at most, paused
 * while the window is hidden, absent without a canvas. It draws no text anyone reads and takes no
 * input. */
export function MatrixRain() {
  const supported = typeof window !== 'undefined' && typeof window.matchMedia === 'function';
  const [active, setActive] = useState(
    () =>
      supported &&
      rainActive(
        document.documentElement,
        window.matchMedia('(prefers-reduced-motion: reduce)').matches,
      ),
  );
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    if (!supported) return;
    const root = document.documentElement;
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    const update = () => setActive(rainActive(root, mq.matches));
    const observer = new MutationObserver(update);
    observer.observe(root, { attributes: true, attributeFilter: ['class'] });
    mq.addEventListener('change', update);
    return () => {
      observer.disconnect();
      mq.removeEventListener('change', update);
    };
  }, [supported]);

  useEffect(() => {
    const el = canvas.current;
    if (!active || el === null) return;
    const ctx = el.getContext('2d');
    if (ctx === null) return;
    let drops: number[] = [];
    let raf = 0;
    let last = 0;
    let running = false;
    const resize = () => {
      el.width = Math.max(1, Math.floor(window.innerWidth));
      el.height = Math.max(1, Math.floor(window.innerHeight));
      const columns = Math.ceil(el.width / CELL);
      drops = Array.from({ length: columns }, () => -Math.floor(Math.random() * 40));
      ctx.fillStyle = '#000a02';
      ctx.fillRect(0, 0, el.width, el.height);
    };
    const frame = (t: number) => {
      raf = requestAnimationFrame(frame);
      if (t - last < Math.max(STEP_MS, 1000 / MAX_FPS)) return;
      last = t;
      ctx.fillStyle = 'rgba(0, 10, 2, 0.1)';
      ctx.fillRect(0, 0, el.width, el.height);
      ctx.font = `${CELL - 4}px monospace`;
      for (let i = 0; i < drops.length; i += 1) {
        const y = (drops[i] ?? 0) * CELL;
        if (y >= 0) {
          // Head near white, then a trail through three greens, bright to dark.
          RAIN_COLORS.forEach((color, k) => {
            const gy = y - k * CELL;
            if (gy < 0) return;
            const g = RAIN_GLYPHS[Math.floor(Math.random() * RAIN_GLYPHS.length)] ?? '0';
            ctx.fillStyle = '#000a02';
            ctx.fillRect(i * CELL, gy - CELL + 3, CELL, CELL);
            ctx.fillStyle = color;
            ctx.fillText(g, i * CELL, gy);
          });
        }
        if (y > el.height && Math.random() > 0.975) drops[i] = 0;
        else drops[i] = (drops[i] ?? 0) + (Math.random() > 0.35 ? 1 : 0);
      }
    };
    const start = () => {
      if (running) return;
      running = true;
      raf = requestAnimationFrame(frame);
    };
    const stop = () => {
      running = false;
      cancelAnimationFrame(raf);
    };
    const onVisibility = () => (document.hidden ? stop() : start());
    resize();
    window.addEventListener('resize', resize);
    document.addEventListener('visibilitychange', onVisibility);
    if (!document.hidden) start();
    return () => {
      stop();
      window.removeEventListener('resize', resize);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [active]);

  if (!supported || !active) return null;
  return <canvas ref={canvas} className="matrix-rain" aria-hidden="true" />;
}
