// M8 phase 4 window smoke: attach to the real WebView2 window (demo mode, DevTools port 9222) and
// drive a fake Run Command: plan, review, execute, monitor to a terminal state, read output, then
// plan again and cancel. Saves screenshots and fails on any uncaught exception or console error.
// No AWS and no credentials: the app runs the demo composition (fakes only).
//
// Launch (local diagnosis only, the debug flag is not shipped):
//   $env:SPICECONEX_DEMO='1'; $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'
//   Start-Process target\debug\app.exe
//   node tests/smoke/window-run-command.mjs docs/design/run-command
import { createRequire } from 'node:module';
import { mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('../..', import.meta.url)));
const { chromium } = createRequire(join(root, 'ui', 'package.json'))('playwright');
const outDir = resolve(process.argv[2] ?? join(root, 'docs', 'design', 'run-command'));
mkdirSync(outDir, { recursive: true });

const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = browser.contexts()[0].pages()[0];
const errors = [];
page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(`console.error: ${m.text()}`);
});
const log = [];
const step = (t) => log.push(t);
const shot = async (name) => {
  const path = join(outDir, `real-window-${name}.png`);
  await page.screenshot({ path });
  step(`screenshot ${name}`);
};
const nav = (name) =>
  page.getByRole('navigation', { name: 'Screens' }).getByRole('button', { name, exact: true }).click();
const assert = (c, t) => {
  if (!c) throw new Error(t);
};
let ok = false;
try {
  await page.reload({ waitUntil: 'load' });
  await page.getByRole('navigation', { name: 'Screens' }).waitFor({ timeout: 20000 });
  const frozen = await page.evaluate(() => Object.isFrozen(Object.prototype));
  assert(frozen, 'Object.prototype is frozen in the real window');
  await page.getByRole('status').filter({ hasText: 'DEMO MODE' }).waitFor({ timeout: 5000 });
  await page.getByRole('combobox', { name: 'Region' }).fill('us-east-1');
  await page.getByRole('button', { name: 'Select context' }).click();
  await page.getByTestId('ctx-account').filter({ hasText: '123456789012' }).waitFor({ timeout: 20000 });
  await nav('Fleet');
  await page.getByRole('button', { name: 'Load fleet' }).click();
  await page.getByText(/^1000 nodes, \d+ SSM calls$/).waitFor({ timeout: 30000 });
  const ready = await page.evaluate(() =>
    [...document.querySelectorAll('section[aria-label="Fleet"] tbody tr')]
      .filter((r) => r.querySelector('input[type=checkbox]') && /Ready/.test(r.innerText))
      .slice(0, 3)
      .map((r) => r.querySelector('td.id')?.textContent ?? ''),
  );
  assert(ready.length >= 2 && ready.every((id) => id !== ''), 'two ready nodes found');

  await nav('Commands');
  await page.getByText('Execute mode: OFF').waitFor({ timeout: 5000 });
  await shot('commands-mode-off');
  await page.getByRole('button', { name: 'Turn on for this context' }).click();
  await page.getByText(/Execute mode: ON/).waitFor({ timeout: 5000 });
  for (const id of ready.slice(0, 2)) await page.getByLabel(`Target ${id}`).check();
  await page.getByRole('textbox', { name: /^Commands \(/ }).fill('systemctl status nginx\nuptime');
  await shot('plan-form');
  await page.getByRole('button', { name: 'Create plan' }).click();
  const review = page.getByRole('region', { name: /^Review plan/ });
  await review.waitFor({ timeout: 10000 });
  assert(await review.getByRole('heading').first().evaluate((h) => h === document.activeElement), 'focus on the review heading');
  assert((await review.getByRole('button', { name: /^Execute/ }).count()) === 1, 'one Execute button');
  assert((await page.getByRole('dialog').count()) === 0, 'no dialog on the review');
  await shot('review');
  await review.getByRole('button', { name: /^Execute on 2 nodes$/ }).click();
  assert((await page.getByRole('dialog').count()) === 0, 'no dialog after Execute');
  const run = page.getByRole('region', { name: /^Run / });
  await run.waitFor({ timeout: 10000 });
  await shot('monitor-sent');
  await run.getByText('Finished: Success').waitFor({ timeout: 60000 });
  await run.getByRole('button', { name: `Open output of ${ready[0]}` }).click();
  await page.getByRole('region', { name: `Output of ${ready[0]}` }).waitFor({ timeout: 10000 });
  await run.getByText(/Targets 2, completed 2, errors 0, delivery timed out 0/).waitFor({ timeout: 5000 });
  await run.getByRole('heading').first().scrollIntoViewIfNeeded();
  await shot('monitor-finished-output');
  await run.getByRole('button', { name: 'Discard run' }).click();

  // Second run: cancel.
  const box = page.locator('input[aria-label^="Target "]:checked');
  while ((await box.count()) > 0) await box.first().uncheck();
  await page.getByLabel(`Target ${ready[0]}`).check();
  await page.getByRole('button', { name: 'Create plan' }).click();
  const review2 = page.getByRole('region', { name: /^Review plan/ });
  await review2.waitFor({ timeout: 10000 });
  await review2.getByRole('button', { name: /^Execute on 1 node$/ }).click();
  const run2 = page.getByRole('region', { name: /^Run / });
  await run2.waitFor({ timeout: 10000 });
  await run2.getByRole('button', { name: 'Cancel command' }).click();
  await run2.getByText('CANCEL REQUESTED').waitFor({ timeout: 10000 });
  await shot('cancel-requested');
  await run2.getByText('Finished: Cancelled').waitFor({ timeout: 60000 });
  await shot('cancel-finished');

  // Grid Glow review, to see the glow on the red and blue parts.
  await nav('Settings');
  await page.locator('input[name=theme][value="grid-glow"]').check();
  await nav('Commands');
  await run2.getByRole('button', { name: 'Discard run' }).click();
  await page.getByRole('button', { name: 'Create plan' }).click();
  await page.getByRole('region', { name: /^Review plan/ }).waitFor({ timeout: 10000 });
  await shot('review-grid-glow');
  await page.getByRole('button', { name: 'Discard plan' }).click();
  await nav('Settings');
  await page.locator('input[name=theme][value="standard"]').check();
  await page.waitForTimeout(500);
  ok = errors.length === 0;
} catch (e) {
  errors.push(`script: ${e instanceof Error ? e.message : String(e)}`);
  await page.screenshot({ path: join(outDir, 'real-window-FAILED.png') }).catch(() => {});
}
console.log(JSON.stringify({ ok, steps: log, uncaughtExceptions: errors }, null, 1));
await browser.close();
process.exit(ok ? 0 : 1);
