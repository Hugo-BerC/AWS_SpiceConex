// Demo-mode end-to-end scenarios (ADR-0012). Each scenario is a named async function that throws
// on the first failed assertion. `env` is { page, host, dataDir, origin, ... } built by run.mjs.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const SHORT = 15_000;
const LONG = 30_000;
// Stop keeps the run in "Ending" for the 5 s kill grace of the plugin, then it ends.
const STOP = 25_000;

function assert(cond, text) {
  if (!cond) throw new Error(text);
}

async function poll(fn, text, timeout = SHORT) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    try {
      last = await fn();
      if (last) return last;
    } catch (e) {
      last = e;
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`timeout (${timeout} ms): ${text}${last instanceof Error ? ` (${last.message})` : ''}`);
}

const nav = (page, name) => page.getByRole('navigation', { name: 'Screens' }).getByRole('button', { name, exact: true }).click();

async function selectDemoContext(env) {
  const { page } = env;
  await poll(async () => (await page.getByRole('combobox', { name: 'Profile' }).inputValue()) !== '', 'profile list loaded');
  await page.getByRole('combobox', { name: 'Region' }).fill('us-east-1');
  await page.getByRole('button', { name: 'Select context' }).click();
  await poll(async () => (await page.getByTestId('ctx-account').innerText()) === '123456789012', 'context bar shows the demo account');
}

async function loadFleet(env) {
  const { page } = env;
  await nav(page, 'Fleet');
  await page.getByRole('button', { name: 'Load fleet' }).click();
  await page.getByText(/^1000 nodes, \d+ SSM calls$/).waitFor({ timeout: LONG });
  const fleet = await page.evaluate(() => window.__e2e.lastFleet);
  env.ready = fleet.rows.filter((r) => r.readiness === 'Ready' && r.managed).map((r) => r.id);
  assert(env.ready.length >= 6, `the demo fleet has at least 6 ready nodes (got ${env.ready.length})`);
  return fleet;
}

const terminalText = (page) => page.locator('[data-testid^="terminal-"]').first().innerText();

async function openOneSession(env, id) {
  const { page } = env;
  await nav(page, 'Fleet');
  await page.getByLabel(`Select ${id}`).check();
  await page.getByRole('button', { name: 'Open 1 session' }).click();
}

const THEME_LABELS = ['Standard', 'Grid', 'Grid Glow', 'Matrix', 'Cyberpunk', 'Cyberpunk 2077', 'NeoTokyo'];
/** Themes that animate when the user has no reduced-motion preference, and that glow red on the production banner. */
const ANIMATED_THEMES = ['Grid Glow', 'Matrix', 'Cyberpunk', 'Cyberpunk 2077', 'NeoTokyo'];
async function chooseTheme(page, label) {
  await nav(page, 'Settings');
  await page.locator(`input[name=theme][value="${label.toLowerCase().replace(' ', '-')}"]`).check();
}
/** An opaque, visible, unanimated banner (no theme may fade, hide or animate a safety cue). */
async function bannerIsPlain(locator) {
  return locator.evaluate((el) => {
    const c = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && c.visibility === 'visible' && c.display !== 'none' && c.opacity === '1' && c.animationName === 'none' && c.backgroundImage === 'none' && !/^rgba\(.*, 0\)$/.test(c.backgroundColor);
  });
}
const wrappedText = (page) =>
  page.evaluate(() => {
    const lines = (el) => {
      const r = document.createRange();
      r.selectNodeContents(el);
      return new Set([...r.getClientRects()].filter((q) => q.width > 0).map((q) => Math.round(q.top))).size;
    };
    const bad = [...document.querySelectorAll('main th, main .chip, main table:not(.sessions-list table) td.id, main td.mono')].filter((el) => lines(el) > 1);
    const rows = [...document.querySelectorAll('main tbody tr')].slice(0, 60);
    const heights = new Set(rows.map((r) => Math.round(r.getBoundingClientRect().height)));
    return { bad: bad.map((el) => `${el.tagName}.${el.className}:${el.textContent.slice(0, 30)}`), heights: heights.size };
  });
const MODE = 'Execute mode: ON';
/** Plan, review, Execute (one press, no dialog, no typed text), then monitor. Returns the run heading. */
async function planAndExecute(env, { production, count }) {
  const { page } = env;
  await nav(page, 'Commands');
  const off = page.getByRole('button', { name: 'Turn on for this context' });
  if (await off.isVisible()) await off.click();
  await page.getByText(new RegExp(MODE)).waitFor({ timeout: SHORT });
  const checked = page.locator('input[aria-label^="Target "]:checked');
  while ((await checked.count()) > 0) await checked.first().uncheck();
  for (const id of env.ready.slice(0, count)) await page.getByLabel(`Target ${id}`).check();
  await page.getByRole('textbox', { name: /^Commands \(/ }).fill('systemctl status nginx');
  await page.getByRole('button', { name: 'Create plan' }).click();
  const review = page.getByRole('region', { name: /^Review plan/ });
  await review.waitFor({ timeout: SHORT });
  assert(await review.getByRole('heading', { name: /^Review plan/ }).evaluate((h) => h === document.activeElement), 'focus starts on the review heading');
  const text = await review.innerText();
  for (const part of ['123456789012', 'us-east-1', 'AWS-RunShellScript', 'ARBITRARY CODE', 'systemctl status nginx', 'Cancel is a request. AWS gives no guarantee']) assert(text.includes(part), `review shows ${part}`);
  for (const id of env.ready.slice(0, count)) assert(text.includes(id), `review lists target ${id}`);
  assert((await review.getByText('PRODUCTION', { exact: true }).count()) === (production ? 1 : 0), `review ${production ? 'has' : 'has no'} the PRODUCTION label`);
  assert((await review.getByRole('button', { name: /^Execute/ }).count()) === 1, 'exactly one Execute button');
  assert((await review.locator('input, textarea, select').count()) === 0, 'the review has no input of any kind');
  const execute = review.getByRole('button', { name: `Execute on ${count} ${count === 1 ? 'node' : 'nodes'}` });
  assert((await execute.evaluate((b) => b.classList.contains('danger'))) === production, `Execute is ${production ? 'danger' : 'primary'} styled`);
  await page.keyboard.press('Enter');
  assert((await page.getByRole('region', { name: /^Run / }).count()) === 0, 'Enter on load does not execute');
  await execute.click();
  assert((await page.getByRole('dialog').count()) === 0, 'no dialog after Execute');
  const run = page.getByRole('region', { name: /^Run / });
  await run.waitFor({ timeout: SHORT });
  assert(await run.getByRole('heading', { name: /^Run / }).evaluate((h) => h === document.activeElement), 'focus moves to the monitor heading');
  return run;
}
export const scenarios = {
  async e2e_demo_banner_visible_on_every_screen(env) {
    const { page } = env;
    for (const tab of ['Fleet', 'Sessions', 'Tunnels', 'Preflight', 'Settings']) {
      await nav(page, tab);
      await page.getByRole('status').filter({ hasText: 'DEMO MODE' }).waitFor({ timeout: SHORT });
    }
    await nav(page, 'Fleet');
  },

  async e2e_select_demo_context(env) {
    const { page } = env;
    await selectDemoContext(env);
    assert((await page.getByTestId('ctx-region').innerText()) === 'us-east-1', 'region shown');
    assert((await page.getByTestId('ctx-profile').innerText()) === 'demo', 'profile shown');
    assert((await page.getByRole('alert').filter({ hasText: 'PRODUCTION' }).count()) === 0, 'no production banner without a pattern');
  },

  async e2e_fleet_loads_1000_nodes(env) {
    const { page } = env;
    await loadFleet(env);
    assert((await page.locator('section[aria-label="Fleet"] tbody tr').count()) === 1000, 'table has 1000 rows');
  },

  async e2e_open_session_non_production_and_terminal_shows_scripted_output(env) {
    const { page } = env;
    env.firstSession = env.ready[0];
    await openOneSession(env, env.firstSession);
    // The tab shows the Name tag (the ID is in its tooltip).
    await page.locator(`section[aria-label="Sessions"] [role=tab][title^="${env.firstSession}"]`).waitFor({ timeout: SHORT });
    await poll(async () => /SpiceConex demo session/.test(await terminalText(page)), 'terminal shows the scripted demo banner');
    assert(!(await page.getByRole('dialog').count()), 'no confirmation for one node in a non-production context');
  },

  async e2e_open_tunnel_reaches_ready(env) {
    const { page } = env;
    await nav(page, 'Tunnels');
    await page.locator('label').filter({ hasText: /^\s*Node/ }).locator('select').selectOption(env.ready[1]);
    await page.getByLabel('Remote port', { exact: true }).fill('5432');
    await page.getByRole('button', { name: 'Start tunnel' }).click();
    const table = page.locator('section[aria-label="Tunnels"] table').last();
    await table.getByRole('cell', { name: 'Ready', exact: true }).waitFor({ timeout: LONG });
    env.tunnelNode = env.ready[1];
  },

  // Layout guard: headers, chips and ids never wrap, and Fleet rows keep one height, at the default
  // window width (1200) and the minimum (900). Long tables scroll inside their frame instead.
  async e2e_tables_do_not_wrap_at_default_and_minimum_width(env) {
    const { page } = env;
    const wrapped = () =>
      page.evaluate(() => {
        const lines = (el) => {
          const r = document.createRange();
          r.selectNodeContents(el);
          return new Set([...r.getClientRects()].filter((q) => q.width > 0).map((q) => Math.round(q.top))).size;
        };
        const bad = [...document.querySelectorAll('main th, main .chip, main table:not(.sessions-list table) td.id, main td.mono')].filter((el) => lines(el) > 1);
        const rows = [...document.querySelectorAll('main tbody tr')].slice(0, 60);
        const heights = new Set(rows.map((r) => Math.round(r.getBoundingClientRect().height)));
        return { bad: bad.map((el) => `${el.tagName}.${el.className}:${el.textContent.slice(0, 30)}`), heights: heights.size };
      });
    for (const [width, height] of [[1200, 800], [900, 700]]) {
      await page.setViewportSize({ width, height });
      for (const tab of ['Fleet', 'Sessions', 'Tunnels']) {
        await nav(page, tab);
        const r = await wrapped();
        assert(r.bad.length === 0, `${tab} at ${width}px: wrapped text ${r.bad.slice(0, 5).join(' | ')}`);
        assert(r.heights <= 1 || tab === 'Sessions', `${tab} at ${width}px: rows have uneven heights`);
      }
    }
    await page.setViewportSize({ width: 1280, height: 900 });
    await nav(page, 'Fleet');
  },
  // Themes (docs/design/ui-themes.md): per theme, the banner and context bar stay visible, tables do not
  // wrap at 1200 and 900, rows are 32 px, a click on a row opens the details drawer, and with reduced motion
  // nothing animates (Grid Glow animates without it).
  async e2e_themes_hold_layout_banners_and_reduced_motion(env) {
    const { page } = env;
    for (const theme of THEME_LABELS) {
      await chooseTheme(page, theme);
      await nav(page, 'Fleet');
      const banner = page.getByRole('status').filter({ hasText: 'DEMO MODE' });
      await banner.waitFor({ timeout: SHORT });
      assert(await bannerIsPlain(banner), `${theme}: demo banner is opaque, visible and not animated`);
      assert(await page.getByRole('banner', { name: 'Context' }).isVisible(), `${theme}: context bar visible`);
      for (const [width, height] of [[1200, 800], [900, 700]]) {
        await page.setViewportSize({ width, height });
        for (const tab of ['Fleet', 'Sessions', 'Tunnels']) {
          await nav(page, tab);
          const r = await wrappedText(page);
          assert(r.bad.length === 0, `${theme} ${tab} at ${width}px: wrapped text ${r.bad.slice(0, 5).join(' | ')}`);
          assert(r.heights <= 1 || tab === 'Sessions', `${theme} ${tab} at ${width}px: uneven row heights`);
        }
        await nav(page, 'Fleet');
        assert(await banner.isVisible(), `${theme}: demo banner visible at ${width}px`);
        assert(await page.getByTestId('ctx-account').isVisible(), `${theme}: account visible at ${width}px`);
      }
      await page.setViewportSize({ width: 1200, height: 800 });
      await nav(page, 'Fleet');
      const rowH = await page.locator('section[aria-label="Fleet"] tbody tr').first().evaluate((e) => Math.round(e.getBoundingClientRect().height));
      assert(rowH === 32, `${theme}: Fleet rows are 32 px (got ${rowH})`);
      assert((await page.locator('.fleet-drawer').count()) === 0, `${theme}: no details drawer until a row is clicked`);
      await page.setViewportSize({ width: 1920, height: 1080 });
      await nav(page, 'Fleet');
      await page.locator('section[aria-label="Fleet"] tbody tr').first().locator('td.id').click();
      await poll(async () => (await page.locator('.fleet-drawer [role=tab]').count()) === 9, `${theme}: the details drawer shows the node with its nine tabs at 1920 px`);
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await poll(async () => (await page.evaluate(() => document.getAnimations().length)) === 0, `${theme}: no animation under reduced motion`);
      await page.emulateMedia({ reducedMotion: 'no-preference' });
      if (ANIMATED_THEMES.includes(theme)) assert((await page.evaluate(() => document.getAnimations().length)) > 0, `${theme} animates without a reduced-motion preference`);
      else assert((await page.evaluate(() => document.getAnimations().length)) === 0, `${theme}: no motion`);
      await page.setViewportSize({ width: 1280, height: 900 });
    }
    await chooseTheme(page, 'Standard');
    await nav(page, 'Fleet');
  },
  // Layout fix (PR layout-fixes): in every theme and at 900, 1280 and 1920 px, Commands, Automation and
  // the Fleet drawer use the full width right of the rail, nothing overflows sideways, radio buttons and
  // check boxes keep their size (a 100 percent wide radio pushed the labels to the right edge), the node
  // table has room, and the Metrics tab cards are a grid whose stats stay inside the card.
  async e2e_layout_commands_automation_fleet_and_metrics_fill_the_width_in_every_theme(
    env,
  ) {
    const { page } = env;
    const shots = process.env.LAYOUT_SHOTS;
    const probe = (selector) =>
      page.evaluate((sel) => {
        const box = (el) => el.getBoundingClientRect();
        const rail = box(document.querySelector("nav.rail"));
        const main = document.querySelector("main");
        const m = box(main);
        const sec = document.querySelector(sel);
        const s = box(sec);
        const small = (type) =>
          Math.max(
            0,
            ...[...sec.querySelectorAll(`input[type=${type}]`)].map(
              (x) => box(x).width,
            ),
          );
        return {
          railRight: rail.right,
          mainWidth: m.width,
          mainRight: m.right,
          secLeft: s.left,
          secRight: s.right,
          secWidth: s.width,
          overflow: main.scrollWidth - main.clientWidth,
          radio: small("radio"),
          check: small("checkbox"),
        };
      }, selector);
    const fits = (r, where) => {
      assert(
        r.secLeft >= r.railRight - 1,
        `${where}: the section starts right of the rail (${r.secLeft} < ${r.railRight})`,
      );
      assert(
        r.secRight <= r.mainRight + 1,
        `${where}: the section ends inside the content column (${r.secRight} > ${r.mainRight})`,
      );
      assert(
        r.secWidth >= r.mainWidth * 0.8,
        `${where}: the section uses the width (${Math.round(r.secWidth)} of ${Math.round(r.mainWidth)})`,
      );
      assert(
        r.overflow <= 1,
        `${where}: no sideways scroll in the content column (${r.overflow})`,
      );
      assert(
        r.radio < 40 && r.check < 40,
        `${where}: radio buttons and check boxes keep their size (${r.radio}, ${r.check})`,
      );
    };
    for (const theme of THEME_LABELS) {
      await chooseTheme(page, theme);
      for (const [width, height] of [
        [900, 800],
        [1280, 900],
        [1920, 1080],
      ]) {
        await page.setViewportSize({ width, height });
        const where = (area) => `${theme} ${area} at ${width}px`;
        await nav(page, "Commands");
        await page
          .locator(
            'section[aria-label="Commands"] table[aria-label="Nodes"] tbody tr',
          )
          .first()
          .waitFor({ timeout: SHORT });
        fits(await probe('section[aria-label="Commands"]'), where("Commands"));
        const table = await page
          .locator('table[aria-label="Nodes"]')
          .evaluate((el) => ({
            w: el.getBoundingClientRect().width,
            section: el.closest("section").getBoundingClientRect().width,
            row: el.querySelector("tbody tr").getBoundingClientRect().height,
          }));
        assert(
          table.w >= table.section * 0.6,
          `${where("Commands")}: the node table has room (${Math.round(table.w)} of ${Math.round(table.section)})`,
        );
        assert(
          table.row <= 40,
          `${where("Commands")}: node rows are one line (${table.row})`,
        );
        if (shots)
          await page.screenshot({
            path: join(
              shots,
              `commands-${theme.replace(" ", "")}-${width}.png`,
            ),
          });
        await page.getByRole("radio", { name: "Any SSM document" }).check();
        await page
          .getByRole("button", { name: /AWS-RunPatchBaseline/ })
          .click();
        await page.getByLabel(/^Operation/).waitFor({ timeout: SHORT });
        fits(
          await probe('section[aria-label="Commands"]'),
          where("Any SSM document"),
        );
        if (shots)
          await page.screenshot({
            path: join(
              shots,
              `document-${theme.replace(" ", "")}-${width}.png`,
            ),
          });
        await page.getByRole("radio", { name: "Custom command" }).check();
        await nav(page, "Automation");
        await page
          .locator('section[aria-label="Automation"]')
          .waitFor({ timeout: SHORT });
        await page.locator(".auto-doc-list button").first().click();
        await page.locator(".params-grid").waitFor({ timeout: SHORT });
        fits(
          await probe('section[aria-label="Automation"]'),
          where("Automation"),
        );
        if (shots)
          await page.screenshot({
            path: join(
              shots,
              `automation-${theme.replace(" ", "")}-${width}.png`,
            ),
          });
        await nav(page, "Fleet");
        await page
          .locator('section[aria-label="Fleet"] tbody tr')
          .first()
          .locator("td.id")
          .click();
        await page
          .locator(".fleet-drawer [role=tab]")
          .first()
          .waitFor({ timeout: SHORT });
        const drawer = await page
          .locator(".fleet-drawer")
          .evaluate((el) => ({
            right: el.getBoundingClientRect().right,
            width: el.getBoundingClientRect().width,
            mainRight: document.querySelector("main").getBoundingClientRect()
              .right,
            tabs: el.querySelectorAll("[role=tab]").length,
            overflowX: el.scrollWidth - el.clientWidth,
          }));
        assert(
          drawer.right <= drawer.mainRight + 1 &&
            drawer.tabs === 9 &&
            drawer.width >= 300,
          `${where("Fleet drawer")}: the drawer is inside the column with nine tabs (${JSON.stringify(drawer)})`,
        );
        await page
          .locator(".fleet-drawer")
          .getByRole("tab", { name: "Metrics" })
          .click();
        await page
          .locator(
            ".fleet-drawer .metric-chart, .fleet-drawer .metrics-panel .empty",
          )
          .first()
          .waitFor({ timeout: LONG });
        const cards = await page.evaluate(() =>
          [
            ...document.querySelectorAll(
              ".fleet-drawer .metric-chart:not(.metric-skeleton)",
            ),
          ].map((c) => ({
            w: c.getBoundingClientRect().width,
            over: c.scrollWidth - c.clientWidth,
          })),
        );
        assert(
          cards.every((c) => c.w >= 240 && c.over <= 1),
          `${where("Metrics")}: chart cards keep their stats inside (${JSON.stringify(cards.slice(0, 3))})`,
        );
        if (shots)
          await page.screenshot({
            path: join(
              shots,
              `fleet-metrics-${theme.replace(" ", "")}-${width}.png`,
            ),
          });
      }
    }
    await chooseTheme(page, "Standard");
    await page.setViewportSize({ width: 1280, height: 900 });
    await nav(page, "Fleet");
  },
  // Drill-down (PR drilldown-skins): ECS shows one level at a time. Entering a cluster replaces the
  // cluster list by its services, a service by its detail; Back, Esc and the breadcrumb return, and the
  // list keeps its search text.
  async e2e_ecs_drilldown_shows_one_level_and_back_restores_the_list(env) {
    const { page } = env;
    await nav(page, 'ECS');
    const visible = () => page.locator('section[aria-label="ECS"] .drill-level:not([hidden])');
    await page.getByRole('button', { name: 'prod-apps' }).waitFor({ timeout: SHORT });
    await page.getByLabel('Search clusters').fill('prod');
    assert((await visible().count()) === 1, 'one level on screen at the list');
    await page.getByRole('button', { name: 'prod-apps' }).click();
    await page.getByRole('button', { name: 'payments' }).waitFor({ timeout: SHORT });
    assert((await visible().count()) === 1, 'one level on screen at the services');
    assert((await page.getByRole('button', { name: 'prod-apps' }).count()) === 0, 'the cluster list is not on screen below the services');
    await page.getByRole('button', { name: 'payments' }).click();
    await page.getByRole('heading', { name: 'payments' }).waitFor({ timeout: SHORT });
    const crumbs = await page.getByRole('navigation', { name: 'Breadcrumb' }).innerText();
    assert(/Clusters\s+prod-apps\s+payments/.test(crumbs.replace(/\n/g, ' ')), `breadcrumb shows the path (got ${crumbs})`);
    assert((await visible().count()) === 1, 'one level on screen at the detail');
    const box = await visible().evaluate((el) => ({ scrolls: getComputedStyle(el).overflowY, w: el.getBoundingClientRect().width, main: el.closest('main').getBoundingClientRect().width }));
    assert(box.scrolls === 'auto' && box.w > box.main * 0.8, `the level scrolls on its own and uses the width (${JSON.stringify(box)})`);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'payments' }).waitFor({ timeout: SHORT });
    await page.getByRole('button', { name: 'Back' }).click();
    await page.getByRole('button', { name: 'prod-apps' }).waitFor({ timeout: SHORT });
    assert((await page.getByLabel('Search clusters').inputValue()) === 'prod', 'the list keeps its search text');
    await nav(page, 'Fleet');
  },
  // Polish: a table wider than its frame scrolls inside the frame and shows every column in every skin
  // (the Cyberpunk chamfer used to clip all but the first column). SKIN_SHOTS=<dir> also photographs the
  // new skins at 1280 px (not a pass criterion).
  async e2e_wide_tables_show_every_column_in_every_skin(env) {
    const { page } = env;
    for (const theme of THEME_LABELS) {
      await chooseTheme(page, theme);
      await page.setViewportSize({ width: 900, height: 800 });
      await nav(page, "ECS");
      await page.getByRole("button", { name: "prod-apps" }).click();
      await page
        .getByRole("button", { name: "payments" })
        .waitFor({ timeout: SHORT });
      const r = await page
        .locator(
          'section[aria-label="ECS"] .drill-level:not([hidden]) .table-wrap',
        )
        .first()
        .evaluate((wrap) => {
          const ths = [...wrap.querySelectorAll("thead th")];
          const last = ths[ths.length - 1];
          wrap.scrollLeft = wrap.scrollWidth;
          const w = wrap.getBoundingClientRect();
          const t = last.getBoundingClientRect();
          const hit = document.elementFromPoint(
            t.left + t.width / 2,
            t.top + t.height / 2,
          );
          return {
            cols: ths.length,
            scrolls: wrap.scrollWidth >= wrap.clientWidth,
            inside: t.right <= w.right + 1 && t.left >= w.left - 1,
            hit: last === hit || last.contains(hit),
            overflow: getComputedStyle(wrap).overflowX,
          };
        });
      assert(
        r.cols >= 3,
        `${theme}: the services table has its columns (got ${r.cols})`,
      );
      assert(
        r.inside && r.hit,
        `${theme}: the last column is reachable inside its frame (${JSON.stringify(r)})`,
      );
      assert(
        r.overflow === "auto" || r.overflow === "scroll",
        `${theme}: the wrapper scrolls on its own (${r.overflow})`,
      );
      const shots = process.env.SKIN_SHOTS;
      if (
        shots &&
        (theme === "Cyberpunk 2077" ||
          theme === "NeoTokyo" ||
          theme === "Cyberpunk")
      ) {
        const slug = theme.toLowerCase().replace(/ /g, "-");
        await page.setViewportSize({ width: 1280, height: 900 });
        await page.screenshot({
          path: join(shots, `${slug}-ecs-services.png`),
        });
        for (const area of ["Fleet", "Tunnels", "Inventory", "Sessions"]) {
          await nav(page, area);
          await page.screenshot({
            path: join(shots, `${slug}-${area.toLowerCase()}.png`),
          });
        }
      }
      await nav(page, "ECS");
      const back = page.getByRole("button", { name: "Back" });
      if ((await back.count()) && (await back.isEnabled())) await back.click();
    }
    await page.setViewportSize({ width: 1280, height: 900 });
    await chooseTheme(page, "Standard");
    await nav(page, "Fleet");
  },
  // History (PR drilldown-skins): Commands has a History tab that lists the commands of the account,
  // including the demo patch baseline run (3 nodes: success, failed, in progress), opens one with its
  // nodes and shows a node output with the patch summary. Reads only.
  async e2e_commands_history_lists_patch_baseline_runs_and_opens_node_output(env) {
    const { page } = env;
    await nav(page, 'Commands');
    await page.getByRole('tab', { name: 'History' }).click();
    const table = page.getByRole('table', { name: 'Command history' });
    await table.waitFor({ timeout: SHORT });
    await table.getByRole('button', { name: 'AWS-RunPatchBaseline' }).first().click();
    const nodes = page.getByRole('table', { name: 'Nodes of the command' });
    await nodes.waitFor({ timeout: SHORT });
    assert((await nodes.locator('tbody tr').count()) === 3, 'the patch baseline run shows its three nodes');
    for (const status of ['Success', 'Failed', 'InProgress']) assert((await nodes.getByText(status, { exact: false }).count()) > 0, `a node is ${status}`);
    await nodes.getByRole('button', { name: 'Show output' }).nth(1).click();
    await page.getByLabel('Patch summary').waitFor({ timeout: SHORT });
    assert(/failed/i.test(await page.getByLabel('Patch summary').innerText()), 'the patch summary lists the failed count');
    await page.getByRole('button', { name: 'Back' }).click();
    await page.getByRole('button', { name: 'Back' }).click();
    await table.waitFor({ timeout: SHORT });
    await page.getByRole('tab', { name: 'Run' }).click();
    await nav(page, 'Fleet');
  },
  async e2e_more_than_3_nodes_requires_confirmation_with_count(env) {
    const { page } = env;
    await nav(page, 'Fleet');
    await page.getByLabel(`Select ${env.firstSession}`).uncheck();
    const targets = env.ready.slice(2, 6);
    for (const id of targets) await page.getByLabel(`Select ${id}`).check();
    await page.getByRole('button', { name: 'Open 4 sessions' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.waitFor({ timeout: SHORT });
    const text = await dialog.innerText();
    for (const id of targets) assert(text.includes(id), `dialog names target ${id}`);
    assert(text.includes('123456789012') && text.includes('us-east-1'), 'dialog names account and region');
    await dialog.getByRole('button', { name: 'Open 4 targets' }).click();
    await dialog.waitFor({ state: 'detached', timeout: SHORT });
    await poll(async () => (await page.getByRole('tab').count()) >= 5, 'five session tabs (1 + 4)');
    env.fourSessions = targets;
  },

  async e2e_hostile_node_name_renders_as_text(env) {
    const { page } = env;
    const hostile = ['<img src=x onerror=alert(1)>', '<script>window.__pwned=1</script>', '\u001b]52;c;ZXZpbA==\u0007'];
    page.on('dialog', (d) => {
      env.failures.push(`unexpected browser dialog: ${d.message()}`);
      void d.dismiss();
    });
    await nav(page, 'Fleet');
    const fleet = await page.evaluate(() => window.__e2e.lastFleet);
    const rows = fleet.rows.map((r, i) => (i < hostile.length ? { ...r, name: hostile[i] } : r));
    await env.host.sink('fleet_loaded', { ...fleet, rows });
    await page.getByRole('cell', { name: hostile[0], exact: true }).waitFor({ timeout: SHORT });
    assert((await page.locator('table img, table script, main img, main script').count()) === 0, 'no element was created from node names');
    assert((await page.evaluate(() => window.__pwned)) === undefined, 'no script from node names ran');
    // Put the real fleet back for the later steps.
    await env.host.sink('fleet_loaded', fleet);
  },

  // B3 (node-diagnostics 7.4): open "Why not reachable?" for the demo node that is running but not
  // listed by Systems Manager and has no instance profile. Its rules give two Problem findings
  // (managed_listing and instance_profile), so the headline says two problems were found.
  async e2e_diagnose_node_demo(env) {
    const { page } = env;
    await nav(page, 'Fleet');
    const row = page.locator('section[aria-label="Fleet"] tbody tr', { hasText: 'demo-no-profile' });
    assert((await row.count()) === 1, 'the demo fleet has one demo-no-profile row');
    const button = row.getByRole('button', { name: 'Why not reachable?' });
    await button.click();
    assert((await button.getAttribute('aria-expanded')) === 'true', 'the button reports expanded');
    const panel = page.getByRole('region', { name: /^Why not reachable\? i-/ }).last();
    await panel.getByText('Based on the fleet loaded at').waitFor({ timeout: SHORT });
    const headline = await panel.locator('.diagnosis-headline').innerText();
    assert(/^Findings consistent with the node not being reachable/.test(headline), `headline: ${headline}`);
    assert((await panel.locator('.diagnosis-finding[data-status="Problem"]').count()) === 2, 'two Problem findings');
    assert((await panel.locator('.diagnosis-finding').count()) === 5, 'five findings for an unmanaged EC2 node');
    assert((await panel.locator('.diagnosis-not-checked li').count()) === 7, 'seven not-checked items');
    assert((await panel.getByRole('heading', { name: 'Not checked by this app' }).count()) === 1, 'not-checked heading');
    await button.click();
    assert((await button.getAttribute('aria-expanded')) === 'false', 'the panel closes');
  },  async e2e_stop_session_and_tunnel_updates_registry(env) {
    const { page } = env;
    await nav(page, 'Sessions');
    await page.locator('section[aria-label="Sessions"] tbody tr', { hasText: env.firstSession }).getByRole('button', { name: /^Stop / }).click();
    const row = page.locator('section[aria-label="Sessions"] tbody tr', { hasText: env.firstSession });
    // An Ended session leaves the list and its tab closes (history stays in the audit log).
    await row.waitFor({ state: 'detached', timeout: STOP });
    assert((await page.locator(`section[aria-label="Sessions"] [role=tab][title^="${env.firstSession}"]`).count()) === 0, 'the session tab closed');
    await nav(page, 'Tunnels');
    await page.getByRole('button', { name: /^Stop tunnel / }).click();
    await page.getByText('No tunnels running.').waitFor({ timeout: STOP });
    assert((await page.locator('nav.rail button', { hasText: 'Tunnels' }).locator('.badge').count()) === 0, 'no Tunnels badge with nothing running');
  },

  // Run Command in demo mode (spec run-command 10.6): plan, review, one Execute press with no
  // dialog and no typed text, monitor to a terminal state, read output as text, then plan again and
  // cancel. The fake backend runs a command as InProgress for two polls, then Success.
  async e2e_run_command_demo(env) {
    const { page } = env;
    const run = await planAndExecute(env, { production: false, count: 2 });
    await run.getByText('Finished: Success').waitFor({ timeout: 45_000 });
    assert((await run.getByRole('row').count()) === 3, 'two node rows and the header');
    await run.getByRole('button', { name: `Open output of ${env.ready[0]}` }).click();
    const out = page.getByRole('region', { name: `Output of ${env.ready[0]}` });
    await out.waitFor({ timeout: SHORT });
    assert((await out.innerText()).includes('nginx.service: active (running)'), 'output is shown as text');
    assert((await page.getByRole('status').filter({ hasText: 'DEMO MODE' }).count()) === 1, 'the demo banner stays visible');
    await run.getByRole('button', { name: 'Discard run' }).click();
    const second = await planAndExecute(env, { production: false, count: 1 });
    await second.getByRole('button', { name: 'Cancel command' }).click();
    await second.getByText('CANCEL REQUESTED').waitFor({ timeout: SHORT });
    await second.getByText(/Cancel is a request\. AWS gives no guarantee/).first().waitFor({ timeout: SHORT });
    await second.getByText('Finished: Cancelled').waitFor({ timeout: 45_000 });
    await page.getByRole('button', { name: 'Discard run' }).click();
    await nav(page, 'Fleet');
  },
  // Connectivity check in demo mode (spec connectivity-preset 6.6): three nodes, five rows. The fake
  // backend answers with mixed results for the first node, all OK for the second and "tool missing"
  // for the third. One Execute press, no dialog, no typed text.
  async e2e_connectivity_check_demo(env) {
    const { page } = env;
    await nav(page, 'Commands');
    const off = page.getByRole('button', { name: 'Turn on for this context' });
    if (await off.isVisible()) await off.click();
    await page.getByText(new RegExp(MODE)).waitFor({ timeout: SHORT });
    await page.getByRole('radio', { name: 'Connectivity check' }).check();
    const checked = page.locator('input[aria-label^="Target "]:checked');
    while ((await checked.count()) > 0) await checked.first().uncheck();
    const ids = env.ready.slice(0, 3);
    for (const id of ids) await page.getByLabel(`Target ${id}`).check();
    const rows = [['db.internal.example', '5432'], ['10.0.0.5', '443'], ['cache.internal.example', '6379'], ['api.internal.example', '8080'], ['10.0.4.12', '22']];
    for (let i = 1; i < rows.length; i += 1) await page.getByRole('button', { name: 'Add row' }).click();
    for (const [i, [host, port]] of rows.entries()) {
      await page.getByLabel(`Host, row ${i + 1}`).fill(host);
      await page.getByLabel(`Port, row ${i + 1}`).fill(port);
    }
    await page.getByRole('button', { name: 'Create plan' }).click();
    const review = page.getByRole('region', { name: /^Review plan/ });
    await review.waitFor({ timeout: SHORT });
    const text = await review.innerText();
    for (const part of ['connectivity-linux-v1', 'Fixed script. It cannot be edited.', 'AWS-RunShellScript', 'db.internal.example', '10.0.4.12', 'Writes nothing']) assert(text.includes(part), `review shows ${part}`);
    assert((await review.getByRole('button', { name: /^Execute/ }).count()) === 1, 'exactly one Execute button');
    assert((await review.locator('input, textarea, select').count()) === 0, 'the review has no input of any kind');
    await review.getByRole('button', { name: 'Execute on 3 nodes' }).click();
    assert((await page.getByRole('dialog').count()) === 0, 'no dialog after Execute');
    const run = page.getByRole('region', { name: /^Run / });
    await run.waitFor({ timeout: SHORT });
    await run.getByText('Finished: Success').waitFor({ timeout: 45_000 });
    const results = run.getByRole('region', { name: 'Connectivity results' });
    await results.getByRole('table').waitFor({ timeout: SHORT });
    await page.getByText(/^Results ready:/).waitFor({ state: 'attached', timeout: SHORT });
    const cells = await results.locator('tbody tr').evaluateAll((trs) => trs.map((tr) => [...tr.querySelectorAll('td')].map((td) => td.textContent ?? '')));
    assert(cells.length === 5 && cells.every((r) => r.length === 3), `5 rows of 3 cells (got ${JSON.stringify(cells)})`);
    const col = (n) => cells.map((r) => r[n].trim().split(' ')[0]);
    assert(JSON.stringify(col(0)) === JSON.stringify(['OK', 'REFUSED', 'TIMEOUT', 'UNREACHABLE', 'UNKNOWN']), `node 1 mixed (got ${col(0)})`);
    assert(JSON.stringify(col(1)) === JSON.stringify(['OK', 'OK', 'OK', 'OK', 'OK']), `node 2 all OK (got ${col(1)})`);
    assert(JSON.stringify(col(2)) === JSON.stringify(Array(5).fill('NO_RESULT')), `node 3 no result (got ${col(2)})`);
    await results.getByText(/Tool missing: none of nc, ncat or \/dev\/tcp/).waitFor({ timeout: SHORT });
    const live = await page.getByText(/^Results ready:/).first().innerText();
    assert(live === 'Results ready: 6 OK, 1 refused, 1 timeout, 1 unreachable, 1 unknown, 5 no result', `live region says the counts (got ${live})`);
    assert((await results.locator('details[open]').count()) === 0 && (await results.locator('details').count()) === 3, 'raw output is collapsed, one per node');
    assert((await page.getByRole('status').filter({ hasText: 'DEMO MODE' }).count()) === 1, 'the demo banner stays visible');
    await page.getByRole('button', { name: 'Discard run' }).click();
    await page.getByRole('radio', { name: 'Custom command' }).check();
    await nav(page, 'Fleet');
  },  async e2e_quit_dialog_lists_runs_and_stop_all_ends_them(env) {
    const { page, host } = env;
    const before = host.events.length;
    const reply = await host.op('close');
    assert(reply.ok === 4, `host reports 4 running runs (got ${JSON.stringify(reply)})`);
    await host.waitEvent('quit_requested', SHORT, before);
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('heading', { name: 'Sessions and tunnels are still running' }).waitFor({ timeout: SHORT });
    assert((await dialog.getByRole('listitem').count()) === 4, 'dialog lists the four running sessions');
    const text = await dialog.innerText();
    for (const id of env.fourSessions) assert(text.includes(id), `quit dialog lists ${id}`);
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await dialog.waitFor({ state: 'detached', timeout: SHORT });
    const again = host.events.length;
    await host.op('close');
    await host.waitEvent('quit_requested', SHORT, again);
    await page.getByRole('dialog').getByRole('button', { name: 'Stop all and quit' }).click();
    await host.waitEvent('app_exit', LONG, again);
    await poll(
      () => host.lastRuns.length > 0 && host.lastRuns.every((r) => r.state === 'Ending' || r.state === 'Ended'),
      'every run is Ending or Ended after stop all',
      STOP,
    );
  },

  // Production: the dialog names the context and needs an explicit Confirm press. Cancel starts
  // nothing. There is no typed field (ADR-0013).
  async e2e_production_context_requires_button_confirmation(env) {
    const { page, host } = env;
    await selectDemoContext(env);
    const banner = page.getByRole('alert').filter({ hasText: 'PRODUCTION' });
    await banner.waitFor({ timeout: SHORT });
    await loadFleet(env);
    const id = env.ready[0];
    await page.getByLabel(`Select ${id}`).check();
    await page.getByRole('button', { name: 'Open 1 session' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.waitFor({ timeout: SHORT });
    assert((await dialog.getByTestId('confirm-account').innerText()) === '123456789012', 'dialog shows the full account');
    assert((await dialog.getByTestId('confirm-region').innerText()).length > 0, 'dialog shows the region');
    assert(/^arn:/.test(await dialog.getByTestId('confirm-principal').innerText()), 'dialog shows the principal');
    assert((await dialog.getByTestId('confirm-operation').innerText()) === 'shell session', 'dialog shows the operation');
    assert(await dialog.getByText(id).first().isVisible(), 'dialog names the target');
    assert((await dialog.getByRole('textbox').count()) === 0, 'dialog has no typed field');
    await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
    await dialog.waitFor({ state: 'detached', timeout: SHORT });
    assert(host.lastRuns.length === 0, 'Cancel starts nothing');
    await page.getByRole('button', { name: 'Open 1 session' }).click();
    await dialog.waitFor({ timeout: SHORT });
    const confirm = dialog.getByRole('button', { name: 'Confirm', exact: true });
    assert(await confirm.isEnabled(), 'Confirm is enabled without typing');
    await confirm.click();
    await dialog.waitFor({ state: 'detached', timeout: SHORT });
    await poll(async () => /SpiceConex demo session/.test(await terminalText(page)), 'production session opened and shows output');
  },
  // Production: the same one-press flow, with the PRODUCTION label and the danger Execute button,
  // and still no dialog and no typed text (ADR-0014).
  async e2e_run_command_production_has_no_confirmation(env) {
    const { page } = env;
    await nav(page, 'Fleet');
    const run = await planAndExecute(env, { production: true, count: 1 });
    assert((await run.getByText('PRODUCTION', { exact: true }).count()) === 1, 'the run heading carries PRODUCTION');
    await run.getByRole('button', { name: 'Cancel command' }).click();
    await run.getByText('CANCEL REQUESTED').waitFor({ timeout: SHORT });
    await run.getByText('Finished: Cancelled').waitFor({ timeout: 45_000 });
    await nav(page, 'Fleet');
  },  // Production cues in every theme: red banner and edge keep their fill, never animate or transition,
  // no magenta anywhere near them, and the confirmation dialog keeps the red Confirm and Escape/focus return.
  async e2e_themes_keep_production_cues(env) {
    const { page } = env;
    for (const theme of THEME_LABELS) {
      await chooseTheme(page, theme);
      await nav(page, 'Fleet');
      const banner = page.getByRole('alert').filter({ hasText: 'PRODUCTION' });
      await banner.waitFor({ timeout: SHORT });
      const info = await banner.evaluate((el) => {
        const c = getComputedStyle(el);
        const bar = getComputedStyle(el.closest('.context-bar'));
        const btn = getComputedStyle(document.querySelector('.context-form button.primary'));
        return { bg: c.backgroundColor, fg: c.color, anim: c.animationName, trans: c.transitionDuration, shadow: c.boxShadow, barAnim: bar.animationName, barTrans: bar.transitionDuration, barShadow: bar.boxShadow, btnBg: btn.backgroundColor, btnShadow: btn.boxShadow, visible: el.getBoundingClientRect().height > 0 };
      });
      assert(info.visible && info.anim === 'none' && info.barAnim === 'none', `${theme}: production banner and edge do not animate`);
      assert(info.trans === '0s' && info.barTrans === '0s', `${theme}: production banner and edge do not transition`);
      assert(info.fg === 'rgb(255, 255, 255)', `${theme}: banner text is white`);
      if (theme !== 'Standard') assert(info.bg === 'rgb(179, 32, 46)', `${theme}: banner fill is #b3202e (got ${info.bg})`);
      assert(!/255, 111, 208|255, 90, 200/.test(info.btnBg + info.btnShadow), `${theme}: no magenta button in a production context`);
      if (theme === 'Grid Glow') {
        assert(/255, 40, 40/.test(info.shadow) && /255, 40, 40/.test(info.barShadow), 'Grid Glow: red edge glow on the banner and the context bar');
        assert(!info.shadow.includes('inset') && !/255, 111, 208/.test(info.shadow), 'Grid Glow: banner glow is red and outside the box');
      } else if (theme === 'Matrix' || theme === 'Cyberpunk') {
        assert(!info.shadow.includes('inset') && !/255, 111, 208|255, 43, 214/.test(info.shadow), `${theme}: banner glow is red and outside the box`);
      } else assert(!/255, 40, 40/.test(info.shadow), `${theme}: no neon on the banner`);
      const id = env.ready[1];
      await page.getByLabel(`Select ${id}`).check();
      const open = page.getByRole('button', { name: /^Open \d+ sessions?$/ });
      await open.focus(); // WebKit does not focus a button on mouse click, so open it from the keyboard.
      await page.keyboard.press('Enter');
      const dialog = page.getByRole('dialog');
      await dialog.waitFor({ timeout: SHORT });
      const confirm = dialog.getByRole('button', { name: 'Confirm', exact: true });
      const cs = await confirm.evaluate((el) => {
        const c = getComputedStyle(el);
        return { bg: c.backgroundColor, anim: c.animationName, trans: c.transitionDuration, shadow: c.boxShadow };
      });
      assert(cs.anim === 'none' && cs.trans === '0s', `${theme}: Confirm does not animate or transition`);
      assert(!/255, 111, 208/.test(cs.bg + cs.shadow), `${theme}: Confirm is never magenta`);
      if (theme === 'Grid Glow') assert(/255, 40, 40/.test(cs.shadow), 'Grid Glow: Confirm has a red glow');
      assert(await dialog.getByText('PRODUCTION', { exact: true }).first().isVisible(), `${theme}: dialog repeats PRODUCTION`);
      await page.keyboard.press('Escape');
      await dialog.waitFor({ state: 'detached', timeout: SHORT });
      assert(await open.evaluate((el) => el === document.activeElement), `${theme}: focus returns to the opener after Escape`);
      await page.getByLabel(`Select ${id}`).uncheck();
    }
    await chooseTheme(page, 'Standard');
    await nav(page, 'Fleet');
  },
};

/** Run after every scenario of an environment (scenarios 11 and 12). */
export const checks = {
  async e2e_no_csp_violation(env) {
    const violations = await env.page.evaluate(() => window.__e2e.violations);
    assert(violations.length === 0, `CSP violations: ${JSON.stringify(violations.slice(0, 5))}`);
    assert(env.consoleErrors.length === 0, `console or page errors: ${JSON.stringify(env.consoleErrors.slice(0, 5))}`);
    assert(env.failures.length === 0, `failures: ${JSON.stringify(env.failures)}`);
  },

  async e2e_no_non_loopback_request(env) {
    assert(env.foreignRequests.length === 0, `requests outside the app origin: ${JSON.stringify(env.foreignRequests.slice(0, 5))}`);
    assert(env.appRequests > 0, 'the app origin served requests (the check saw traffic)');
  },

  async e2e_audit_files_only_under_demo_dir(env) {
    const info = (await env.host.op('info')).ok;
    assert(info.demo === true, 'host runs the demo composition');
    const demoAudit = join(env.dataDir, 'demo', 'audit');
    assert(existsSync(demoAudit), 'demo audit directory exists');
    assert(!existsSync(join(env.dataDir, 'audit')), 'the real audit directory was not created');
    const files = readdirSync(demoAudit).filter((f) => f.endsWith('.jsonl'));
    assert(files.length > 0, 'audit file written');
    const text = files.map((f) => readFileSync(join(demoAudit, f), 'utf8')).join('\n');
    for (const action of env.expectAudit) assert(text.includes(`"${action}"`), `audit has ${action}`);
    const verify = (await env.host.call('verify_audit')).ok;
    assert(verify.ok === true, 'audit chain verifies');
  },
};
