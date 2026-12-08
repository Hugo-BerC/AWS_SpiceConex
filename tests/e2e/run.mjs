// Demo-mode end-to-end run (ADR-0012). Drives the built UI (ui/dist) in a real browser against the
// real demo backend (crates/app/examples/e2e_host.rs) through a stdio bridge. No AWS, no credentials,
// no listener: the page is served from disk by request interception on a fake origin, and every
// request outside that origin is aborted and counted as a failure.
//
// Usage: node tests/e2e/run.mjs [--strict-style] [--host-wrapper no-network] [--only <scenario>]
// Browser: msedge on Windows (as spike S2), WebKit elsewhere.
import { createRequire } from 'node:module';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, extname, join, normalize, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Host, hostArgv, hostBinary } from './host.mjs';
import { checks, scenarios } from './scenarios.mjs';
import { shimSource } from './tauri-shim.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
// Playwright is a devDependency of ui/ (spike S2). Resolve it from there.
const { chromium, webkit } = createRequire(join(root, 'ui', 'package.json'))('playwright');
const ORIGIN = 'http://spiceconex.test';
const dist = join(root, 'ui', 'dist');
const out = (s) => process.stdout.write(`${s}\n`);

const argv = process.argv.slice(2);
const flag = (name) => argv.includes(name);
const option = (name) => (argv.includes(name) ? argv[argv.indexOf(name) + 1] : undefined);
const strict = flag('--strict-style');
const wrapper = option('--host-wrapper');
const only = option('--only');

/** The security section of the Tauri window configuration. The CSP and the freeze are read from it, never copied. */
const tauriSecurity = JSON.parse(readFileSync(join(root, 'crates', 'app', 'tauri.conf.json'), 'utf8')).app.security;
/** What Tauri injects into every page when `freezePrototype` is true (tauri 2 `scripts/freeze_prototype.js`). */
const FREEZE_PROTOTYPE = 'Object.freeze(Object.prototype)';
/** The CSP of the real window. */
function cspHeader() {
  const csp = { ...tauriSecurity.csp };
  if (strict) csp['style-src'] = "'self'";
  return Object.entries(csp)
    .map(([k, v]) => `${k} ${v}`)
    .join('; ');
}

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.json': 'application/json', '.woff2': 'font/woff2', '.ico': 'image/x-icon' };

/** Start-up budget of an environment: first render and start-up calls. */
const STARTUP_MS = 30000;

/**
 * B66: resolve every font the UI asks for once, before any scenario clock runs. On a cold Windows
 * runner the first lookup of a font family blocks the renderer's main thread inside layout
 * (FontDataService::MatchFamilyName, one 13 s layout in CI run 48144199299), so timers, animation
 * frames and React renders stop and a scenario wait times out. The font stacks are read from the
 * built CSS, never copied. The call returns when layout with every stack and weight has finished.
 */
async function warmFonts(browser, deadline) {
  const began = Date.now();
  const css = readdirSync(join(dist, 'assets'))
    .filter((f) => f.endsWith('.css'))
    .map((f) => readFileSync(join(dist, 'assets', f), 'utf8'))
    .join('\n');
  const families = [...new Set([...css.matchAll(/font-family:\s*([^;}]+)/g)].map((m) => m[1].trim()))];
  const weights = [...new Set(['400', ...[...css.matchAll(/font-weight:\s*(\d{3})/g)].map((m) => m[1])])];
  const context = await browser.newContext();
  try {
    const page = await context.newPage();
    // A blank page with the UI's own stylesheet, so var(--font-ui) and var(--font-mono) resolve.
    // No script of the UI runs and nothing is fetched.
    await page.setContent(`<style>${css.replaceAll('</style', '')}</style><body></body>`);
    const work = page.evaluate(
      ({ families, weights }) =>
        new Promise((resolve) => {
          const text = Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i)).join('');
          for (const family of families)
            for (const weight of weights)
              for (const style of ['normal', 'italic']) {
                const span = document.createElement('span');
                span.style.fontFamily = family;
                span.style.fontWeight = weight;
                span.style.fontStyle = style;
                span.textContent = text;
                document.body.append(span);
              }
          // Forces style and layout, which is where the font lookups happen.
          const width = document.body.getBoundingClientRect().width;
          requestAnimationFrame(() => requestAnimationFrame(() => resolve(`${document.body.childElementCount} runs, width ${Math.round(width)}`)));
        }),
      { families, weights },
    );
    let timer;
    const late = new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error(`font warm-up did not finish within the ${STARTUP_MS} ms start-up budget`)), Math.max(1, deadline - Date.now()));
    });
    const result = await Promise.race([work, late]).finally(() => clearTimeout(timer));
    out(`fonts warmed in ${Date.now() - began} ms (${result}; families ${families.join(' | ')})`);
  } finally {
    await context.close();
  }
}

async function newEnv(browser, name, settingsToml, startBy) {
  const dataDir = mkdtempSync(join(tmpdir(), `spiceconex-e2e-${name}-`));
  if (settingsToml !== undefined) {
    mkdirSync(join(dataDir, 'demo'), { recursive: true });
    writeFileSync(join(dataDir, 'demo', 'settings.toml'), settingsToml);
  }
  const began = Date.now();
  const host = new Host(hostArgv({ root, binary: hostBinary(root), dataDir, wrapper }));
  await host.ready;
  const hostMs = Date.now() - began;
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  const page = await context.newPage();
  const env = { name, dataDir, host, page, context, consoleErrors: [], foreignRequests: [], failures: [], appRequests: 0, expectAudit: [], calls: [], navigations: [], t0: Date.now() };
  const csp = cspHeader();
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== ORIGIN) {
      env.foreignRequests.push(`${route.request().method()} ${url.origin}${url.pathname}`);
      await route.abort();
      return;
    }
    env.appRequests += 1;
    const rel = normalize(decodeURIComponent(url.pathname === '/' ? '/index.html' : url.pathname));
    const file = join(dist, rel);
    if (!file.startsWith(dist + sep) || !existsSync(file)) {
      await route.fulfill({ status: 404, body: 'not found' });
      return;
    }
    await route.fulfill({
      status: 200,
      body: readFileSync(file),
      headers: { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream', 'content-security-policy': csp },
    });
  });
  page.on('request', (r) => {
    const u = r.url();
    if (!u.startsWith(ORIGIN) && !/^(data|about|blob):/.test(u)) env.foreignRequests.push(`(request event) ${r.method()} ${u.slice(0, 80)}`);
  });
  page.on('websocket', (w) => env.foreignRequests.push(`websocket ${w.url().slice(0, 80)}`));
  page.on('console', (m) => {
    if (m.type() === 'error') env.consoleErrors.push(m.text().slice(0, 200));
  });
  page.on('pageerror', (e) => env.consoleErrors.push(String(e.message).slice(0, 200)));
  page.on('crash', () => env.consoleErrors.push('page crashed'));
  // B66: main-frame documents committed (1 expected). A second one would replace the page under the driver.
  page.on('framenavigated', (f) => {
    if (f === page.mainFrame()) env.navigations.push(`${Date.now() - env.t0}:${f.url().slice(0, 60)}`);
  });
  // B66: timeline of every backend call (start and end, ms since the environment began), printed on failure.
  await page.exposeFunction('__e2eInvoke', (cmd, args) => {
    const call = { cmd, start: Date.now() - env.t0, end: null };
    env.calls.push(call);
    return new Promise((resolve) =>
      host.call(cmd, args).then((r) => {
        call.end = Date.now() - env.t0;
        resolve(r);
      }),
    );
  });
  // B66: a Playwright trace (no sources) is kept only when a scenario fails.
  await context.tracing.start({ screenshots: true, snapshots: true, sources: false });
  // B60: the real window freezes Object.prototype before any page script runs. Do the same here, so a
  // bundled dependency that assigns an inherited read-only property (toString, valueOf) fails in CI.
  if (tauriSecurity.freezePrototype === true) await page.addInitScript(FREEZE_PROTOTYPE);
  await page.addInitScript(shimSource('__e2eInvoke'));
  host.sink = (event, payload) => page.evaluate(([e, p]) => window.__e2eEmit(e, p), [event, payload]);
  // TEMPORARY B66 probe: when each execution context appears, when frames are produced, when the
  // main world sees the nav, and when a trivial utility-world locator answers.
  const ctxLog = [];
  const chromeTrace = browser.startTracing !== undefined && process.platform === 'win32' && name === 'a';
  if (chromeTrace) {
    await browser.startTracing(page, {
      categories: ['-*', 'toplevel', 'devtools.timeline', 'disabled-by-default-devtools.timeline', 'disabled-by-default-devtools.timeline.frame', 'v8.execute', 'blink.user_timing', 'gpu', 'viz', 'ipc', 'mojom', 'renderer.scheduler', 'cc', 'benchmark'],
    });
  }
  const samples = [];
  let sampling = true;
  const sampler = (async () => {
    while (sampling) {
      const s0 = Date.now() - env.t0;
      const v = await Promise.race([
        page
          .evaluate(
            () =>
              new Promise((resolve) => {
                const head = `${document.querySelector('nav[aria-label="Screens"]') ? 'N' : '-'}${document.visibilityState[0]}`;
                const t = performance.now();
                const timer = setTimeout(() => resolve(`${head}r-`), 1000);
                requestAnimationFrame(() => {
                  clearTimeout(timer);
                  resolve(`${head}r${Math.round(performance.now() - t)}`);
                });
              }),
          )
          .catch((e) => `E(${String(e.message).slice(0, 30)})`),
        new Promise((r) => setTimeout(() => r('T'), 2000)),
      ]);
      samples.push(`${s0}:${v}@${Date.now() - env.t0 - s0}`);
      await new Promise((r) => setTimeout(r, 250));
    }
  })();
  const pageMs = Date.now() - env.t0;
  await page.goto(`${ORIGIN}/`);
  const gotoMs = Date.now() - env.t0;
  const htmlLocator = page.locator('html').waitFor({ state: 'attached', timeout: 30000 }).then(() => Date.now() - env.t0, (e) => `fail ${String(e.message).slice(0, 40)}`);
  // One 30 s start-up budget covers the first render and the start-up calls (and, for the first
  // environment, the font warm-up before it).
  const deadline = startBy ?? Date.now() + STARTUP_MS;
  try {
    await page.getByRole('navigation', { name: 'Screens' }).waitFor({ timeout: Math.max(1, deadline - Date.now()) });
    const navMs = Date.now() - env.t0;
    // Printed after the first scenario of the environment, which is where both CI failures happened.
    env.b66 = async (slow) => {
      sampling = false;
      await sampler;
      if (chromeTrace) {
        const buf = await browser.stopTracing().catch(() => null);
        if (buf !== null && (slow || navMs > 2500 || process.env.B66_FORCE)) {
          mkdirSync(join(root, 'tests', 'e2e', 'out'), { recursive: true });
          writeFileSync(join(root, 'tests', 'e2e', 'out', `chrome-trace-${name}.json`), buf);
          ctxLog.push(`chrome trace saved (${buf.length} bytes)`);
        }
      }
      out(`B66 probe env ${name}: nav ${navMs}, html locator ${await htmlLocator}, contexts ${ctxLog.join(' ')}, samples ${slow || navMs > 2500 ? samples.join(' ') : samples.slice(-3).join(' ')}`);
    };
    await startupAnswered(env, deadline);
    // B66: start-up phases, printed on every run so a slow runner shows where the time went.
    out(`env ${name} ready: host ${hostMs} ms, then page ${pageMs}, loaded ${gotoMs}, navigation ${navMs}, start-up calls ${Date.now() - env.t0} ms (${env.calls.map((c) => `${c.cmd}@${c.start}-${c.end}`).join(' ')}) documents ${env.navigations.join(',')}`);
  } catch (e) {
    sampling = false;
    out(`B66 probe env ${name} failed: contexts ${ctxLog.join(' ')}, samples ${samples.join(' ')}`);
    // B60: a blank page is the symptom of a start-up exception. Say which one.
    const calls = env.calls.map((c) => `${c.cmd}@${c.start}-${c.end ?? 'pending'}`).join(' ') || 'none';
    await closeEnv(env);
    throw new Error(`UI did not start (frozen prototype: ${tauriSecurity.freezePrototype === true}): ${e instanceof Error ? e.message : String(e)}. Calls: ${calls}. Console: ${env.consoleErrors.join(' | ') || 'none'}`, { cause: e });
  }
  return env;
}
/** The commands the UI sends once at start (App.tsx). Its settings decide the demo banner. */
const STARTUP_CALLS = ['list_profiles', 'get_settings', 'preflight'];
/** B66: the UI is ready only once every start-up call reached the host and the host replied. */
async function startupAnswered(env, deadline) {
  const done = () => STARTUP_CALLS.every((cmd) => env.calls.some((c) => c.cmd === cmd && c.end !== null));
  while (!done()) {
    if (Date.now() > deadline) {
      const missing = STARTUP_CALLS.filter((cmd) => !env.calls.some((c) => c.cmd === cmd));
      throw new Error(`start-up calls not answered within 30000 ms (never received from the page: ${missing.join(', ') || 'none'})`);
    }
    await new Promise((r) => setTimeout(r, 50));
  }
}

/** B66: what a CI failure needs to be explained: timeline of backend calls, host events, console, trace. */
async function diagnose(env, name) {
  const age = Date.now() - env.t0;
  out(`  diag env=${env.name} age=${age} ms calls=${env.calls.map((c) => `${c.cmd}@${c.start}-${c.end ?? 'pending'}`).join(' ')}`);
  out(`  diag host events=${env.host.events.map((e) => e.event).slice(-12).join(',')} foreign requests=${env.foreignRequests.length} navigations=${env.navigations.join(',')} exited=${env.host.child.exitCode}`);
  out(`  diag console errors (${env.consoleErrors.length}): ${env.consoleErrors.join(' | ') || 'none'}`);
  // A hung page would also hang this evaluate, so it gets its own 5 s limit.
  const hung = new Promise((r) => setTimeout(() => r('unavailable: page did not answer within 5000 ms'), 5000));
  const probe = env.page
    .evaluate(() =>
      JSON.stringify({
        url: location.pathname,
        nav: document.querySelectorAll('nav[aria-label="Screens"] button').length,
        rootChildren: document.getElementById('root')?.childElementCount ?? null,
        status: [...document.querySelectorAll('[role="status"]')].map((n) => n.textContent?.slice(0, 40)),
        alerts: [...document.querySelectorAll('[role="alert"]')].map((n) => n.textContent?.slice(0, 120)),
        now: Math.round(performance.now()),
        loadEnd: Math.round(performance.getEntriesByType('navigation')[0]?.loadEventEnd ?? -1),
      }),
    )
    .catch((e) => `unavailable: ${e.message}`);
  const perf = await Promise.race([probe, hung]);
  out(`  diag page ${String(perf).slice(0, 600)}`);
  await env.context.tracing.stop({ path: join(root, 'tests', 'e2e', 'out', `trace-${name}.zip`) }).catch(() => {});
}
async function closeEnv(env) {
  await env.context.close();
  await env.host.close();
  rmSync(env.dataDir, { recursive: true, force: true });
}

let failed = false;
async function step(env, name, fn) {
  if (only !== undefined && only !== name) return true;
  const start = Date.now();
  try {
    await fn(env);
    out(`PASS ${name} (${Date.now() - start} ms)`);
    // B66: a slow pass is the early sign of the flake. Show the backend calls made during the step.
    if (Date.now() - start > 5000) out(`  slow step calls=${env.calls.filter((c) => c.start >= start - env.t0).map((c) => `${c.cmd}@${c.start}-${c.end ?? 'pending'}`).join(' ') || 'none'}`);
    const probe = env.b66;
    env.b66 = undefined;
    await probe?.(Date.now() - start > 2500);
    return true;
  } catch (e) {
    failed = true;
    out(`FAIL ${name}: ${e instanceof Error ? e.message : String(e)}`);
    const probe = env.b66;
    env.b66 = undefined;
    await probe?.(true);
    mkdirSync(join(root, 'tests', 'e2e', 'out'), { recursive: true });
    await diagnose(env, name);
    await env.page.screenshot({ path: join(root, 'tests', 'e2e', 'out', `${name}.png`) }).catch(() => {});
    return false;
  }
}

async function runEnv(env, list, audit) {
  env.expectAudit = audit;
  for (const name of list) if (!(await step(env, name, scenarios[name]))) return false;
  return true;
}

async function main() {
  const browserType = process.platform === 'win32' ? chromium : webkit;
  const browser = await browserType.launch(process.platform === 'win32' ? { channel: 'msedge' } : {});
  out(`e2e browser=${process.platform === 'win32' ? 'msedge' : 'webkit'} csp=${strict ? 'strict style-src' : 'tauri.conf.json'} host=${wrapper ?? 'direct'}`);
  const envs = [];
  try {
    // The first environment's start-up budget also covers the font warm-up (B66).
    const startBy = Date.now() + STARTUP_MS;
    await warmFonts(browser, startBy);
    const a = await newEnv(browser, 'a', undefined, startBy);
    envs.push(a);
    if (strict) {
      // B49 probe: the same flow with `style-src 'self'` only. Records what breaks, never fails the run.
      for (const n of ['e2e_select_demo_context', 'e2e_fleet_loads_1000_nodes', 'e2e_open_session_non_production_and_terminal_shows_scripted_output']) {
        const ok = await step(a, n, scenarios[n]);
        if (!ok) out(`B49 probe: ${n} did not pass under style-src 'self'`);
        failed = false;
      }
      const v = await a.page.evaluate(() => window.__e2e.violations);
      const kinds = [...new Set(v.map((x) => x.directive))];
      out(`B49 probe: ${v.length} CSP violations under style-src 'self' (directives: ${kinds.join(', ') || 'none'}); console errors: ${a.consoleErrors.length}`);
      return;
    }
    const listA = Object.keys(scenarios).filter((n) => n !== 'e2e_production_context_requires_typed_last_4_digits');
    const okA = await runEnv(a, listA, ['context_selected', 'session_start', 'tunnel_start', 'terminate']);
    // Scenario 6 runs against a second host whose demo settings mark the demo profile as production
    // (read through the normal settings path, not through a command).
    const b = await newEnv(browser, 'b', 'schema_version = 1\nproduction_patterns = ["demo"]\n');
    envs.push(b);
    const okB = await runEnv(b, ['e2e_production_context_requires_typed_last_4_digits'], ['context_selected', 'session_start']);
    for (const env of envs) {
      if (env === a && !okA) continue;
      if (env === b && !okB) continue;
      if (only !== undefined && !(only in checks)) continue;
      for (const [name, fn] of Object.entries(checks)) await step(env, name, fn);
    }
  } finally {
    for (const env of envs) await closeEnv(env).catch(() => {});
    await browser.close();
  }
}

await main();
out(failed ? 'E2E FAILED' : 'E2E PASSED');
process.exit(failed ? 1 : 0);
