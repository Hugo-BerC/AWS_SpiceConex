// Installer smoke test (M7). Dependency-free Node, one file, per-OS branches.
// Usage: node tests/smoke/run.mjs <installer-file | release-dir> [--seconds N] [--no-window]
// Steps: verify SHA256SUMS (when present) -> install to a temp per-user location (no admin, no sudo) ->
// check files -> `--self-check` -> launch the demo window and keep it alive N seconds -> uninstall ->
// assert the app files are gone and the user data directory is untouched.
// Every process it starts is killed in `finally`. Exit code is non-zero on any failure.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync, copyFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { verifyChecksums } from '../../scripts/make-checksums.mjs';
import { checkVersions, readVersions } from '../../scripts/release-version.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
export const INSTALLER_EXT = { win32: ['.exe'], darwin: ['.dmg'], linux: ['.deb', '.appimage'] };

export function parseArgs(argv) {
  const out = { target: null, seconds: 8, window: true };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--seconds') {
      const n = Number(argv[++i]);
      if (!Number.isFinite(n) || n < 1 || n > 600) throw new Error('--seconds must be 1 to 600');
      out.seconds = n;
    } else if (a === '--no-window') out.window = false;
    else if (a.startsWith('--')) throw new Error(`unknown option ${a}`);
    else if (out.target === null) out.target = a;
    else throw new Error('only one installer path is accepted');
  }
  if (!out.target) throw new Error('usage: run.mjs <installer-file | release-dir> [--seconds N] [--no-window]');
  return out;
}

export function detectPlatform(p = process.platform) {
  if (!INSTALLER_EXT[p]) throw new Error(`unsupported platform ${p}`);
  return p;
}

// The number of allowlisted commands, read from `crates/app/src/command_names.rs` (`[&str; N]`), so the
// smoke test follows the IPC allowlist instead of a hard-coded count. Returns null when the source is not
// next to the script; the count check then accepts any number.
export function expectedCommandCount(root = join(dirname(fileURLToPath(import.meta.url)), '..', '..')) {
  const src = join(root, 'crates', 'app', 'src', 'command_names.rs');
  if (!existsSync(src)) return null;
  const m = /COMMAND_NAMES:\s*\[&str;\s*(\d+)\]/.exec(readFileSync(src, 'utf8'));
  return m ? Number(m[1]) : null;
}

// Returns the list of problems with the `--self-check` output (empty when it matches).
export function matchSelfCheck(text, expectedCommands = 44) {
  const errors = [];
  const countRe =
    expectedCommands == null
      ? /^self-check: \d+ allowlisted commands$/m
      : new RegExp(`^self-check: ${expectedCommands} allowlisted commands$`, 'm');
  const need = [
    [countRe, `allowlisted command count ${expectedCommands ?? 'any'}`],
    [/^self-check: demo banner state = visible$/m, 'demo banner state = visible'],
    [/^self-check: preflight connect_allowed = (true|false)$/m, 'preflight line'],
    [/^self-check: no network: /m, 'no-network line'],
    [/^self-check: ok$/m, 'final ok line'],
  ];
  for (const [re, what] of need) if (!re.test(text)) errors.push(`self-check output lacks: ${what}`);
  if (/MISSING/.test(text)) errors.push('self-check reports a MISSING demo banner');
  return errors;
}

// Picks the installer for this platform from a directory listing (the staged label contains the version).
export function pickInstaller(names, platform, version) {
  const exts = INSTALLER_EXT[platform];
  const hits = names.filter((n) => exts.includes(extname(n).toLowerCase()) && n.includes(`_${version}_`));
  hits.sort((a, b) => exts.indexOf(extname(a).toLowerCase()) - exts.indexOf(extname(b).toLowerCase()));
  return hits[0] ?? null;
}

const log = (m) => console.log(`smoke: ${m}`);
function fail(m) {
  throw new Error(m);
}
function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { encoding: 'utf8', timeout: opts.timeout ?? 300000, windowsHide: true, ...opts });
  if (r.error) fail(`${cmd} failed to start: ${r.error.message}`);
  return r;
}
function walk(dir) {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}
function killTree(child) {
  if (!child || child.exitCode !== null || !child.pid) return;
  if (process.platform === 'win32') spawnSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true });
  else {
    try {
      process.kill(-child.pid, 'SIGKILL');
    } catch {
      try {
        child.kill('SIGKILL');
      } catch {
        /* already gone */
      }
    }
  }
}

function findExe(dir, platform) {
  const all = walk(dir);
  if (platform === 'win32') {
    return all.find((p) => extname(p).toLowerCase() === '.exe' && !/^uninstall/i.test(basename(p))) ?? null;
  }
  if (platform === 'darwin') return all.find((p) => /\.app\/Contents\/MacOS\/[^/]+$/.test(p.replaceAll('\\', '/'))) ?? null;
  return all.find((p) => /(^|[\\/])usr[\\/]bin[\\/][^\\/]+$/.test(p) && !/\.(so|sh)$/.test(p)) ?? null;
}

// Installs into `inst`. Returns { exe, uninstall(): void }.
function install(installer, inst, platform) {
  mkdirSync(inst, { recursive: true });
  if (platform === 'win32') {
    // NSIS currentUser mode: no elevation. /D must be last and unquoted.
    const r = run(installer, ['/S', `/D=${inst}`], { timeout: 180000 });
    if (r.status !== 0) fail(`silent install exited ${r.status}`);
    const uninst = join(inst, 'uninstall.exe');
    return {
      uninstall() {
        // `_?=` keeps the uninstaller in-process so we can wait for it.
        const u = run(uninst, ['/S', `_?=${inst}`], { timeout: 180000 });
        if (u.status !== 0) fail(`silent uninstall exited ${u.status}`);
        rmSync(inst, { recursive: true, force: true });
      },
      hasUninstaller: existsSync(uninst),
    };
  }
  if (platform === 'linux') {
    if (installer.toLowerCase().endsWith('.deb')) {
      const r = run('dpkg-deb', ['-x', installer, inst]);
      if (r.status !== 0) fail(`dpkg-deb -x failed: ${r.stderr}`);
    } else {
      const copy = join(inst, basename(installer));
      copyFileSync(installer, copy);
      run('chmod', ['+x', copy]);
      const r = run(copy, ['--appimage-extract'], { cwd: inst });
      if (r.status !== 0) fail(`--appimage-extract failed: ${r.stderr}`);
    }
    return { uninstall: () => rmSync(inst, { recursive: true, force: true }), hasUninstaller: true };
  }
  // macOS: mount read-only, copy the .app, detach.
  // Hosted runners answer 'attach canceled' when hdiutil has no stdin to read (spawnSync gives it none)
  // or when a private -mountpoint is refused. Feed 'Y' on stdin, try the temp mount point, then let
  // hdiutil choose one under /Volumes and read it from the plist output.
  const tmpMnt = mkdtempSync(join(tmpdir(), 'spiceconex-mnt-'));
  const base = ['attach', '-nobrowse', '-noautoopen', '-noverify', '-readonly'];
  let a;
  let mnt = tmpMnt;
  for (let i = 0; i < 4; i++) {
    const own = i < 2;
    a = run('hdiutil', own ? [...base, '-mountpoint', tmpMnt, installer] : [...base, '-plist', installer], { input: 'Y\n' });
    if (a.status === 0) {
      if (!own) {
        const m = /<key>mount-point<\/key>\s*<string>([^<]+)<\/string>/.exec(a.stdout ?? '');
        if (!m) fail('hdiutil attach gave no mount point');
        mnt = m[1];
      }
      break;
    }
    spawnSync('sleep', ['5']);
  }
  if (a.status !== 0) fail(`hdiutil attach failed: ${a.stderr}`);
  try {
    const app = readdirSync(mnt).find((n) => n.endsWith('.app'));
    if (!app) fail('no .app inside the dmg');
    const c = run('cp', ['-R', join(mnt, app), inst]);
    if (c.status !== 0) fail(`copy of the app failed: ${c.stderr}`);
    // The release build signs ad-hoc (or with a Developer ID): the copied bundle must carry a valid signature.
    const v = run('codesign', ['--verify', '--deep', '--strict', join(inst, app)]);
    if (v.status !== 0) fail(`codesign --verify failed: ${(v.stderr ?? '').slice(0, 300)}`);
    console.log('smoke: code signature verified');
  } finally {
    run('hdiutil', ['detach', '-force', mnt]);
    rmSync(tmpMnt, { recursive: true, force: true });
  }
  return { uninstall: () => rmSync(inst, { recursive: true, force: true }), hasUninstaller: true };
}

function dataDirSentinel(identifier, platform) {
  const base =
    platform === 'win32'
      ? process.env.APPDATA ?? join(homedir(), 'AppData', 'Roaming')
      : platform === 'darwin'
        ? join(homedir(), 'Library', 'Application Support')
        : process.env.XDG_DATA_HOME ?? join(homedir(), '.local', 'share');
  const dir = join(base, identifier);
  const created = !existsSync(dir);
  mkdirSync(dir, { recursive: true });
  const file = join(dir, `smoke-sentinel-${process.pid}.txt`);
  writeFileSync(file, 'smoke sentinel, safe to delete\n');
  return {
    file,
    cleanup() {
      rmSync(file, { force: true });
      if (created) {
        try {
          if (readdirSync(dir).length === 0) rmSync(dir, { recursive: true });
        } catch {
          /* leave it */
        }
      }
    },
  };
}

async function launchWindow(exe, platform, seconds, started) {
  const env = { ...process.env, SPICECONEX_DEMO: '1' };
  let cmd = exe;
  let args = [];
  if (platform === 'linux' && !process.env.DISPLAY) {
    if (run('which', ['xvfb-run']).status !== 0) fail('no DISPLAY and no xvfb-run: cannot launch the window');
    cmd = 'xvfb-run';
    args = ['-a', exe];
  }
  const child = spawn(cmd, args, { env, stdio: 'ignore', detached: platform !== 'win32', windowsHide: false });
  started.push(child);
  let early = null;
  child.on('exit', (code, sig) => (early = `exited early (code ${code}, signal ${sig})`));
  child.on('error', (e) => (early = `failed to start: ${e.message}`));
  await new Promise((r) => setTimeout(r, seconds * 1000));
  if (early) fail(`demo window process ${early}`);
  log(`demo window process ${child.pid} alive after ${seconds}s`);
  killTree(child);
  await new Promise((r) => setTimeout(r, 1500));
}

export async function main(argv) {
  const opts = parseArgs(argv);
  const platform = detectPlatform();
  const { version, errors: verr } = checkVersions(readVersions(ROOT));
  if (verr.length) fail(verr.join('; '));
  const target = resolve(opts.target);
  if (!existsSync(target)) fail(`not found: ${target}`);
  const dir = statSync(target).isDirectory() ? target : dirname(target);
  const installer = statSync(target).isDirectory() ? (() => {
    const n = pickInstaller(readdirSync(target), platform, version);
    if (!n) fail(`no installer for ${platform} version ${version} in ${target}`);
    return join(target, n);
  })() : target;
  log(`platform ${platform}, version ${version}, installer ${basename(installer)}`);

  if (existsSync(join(dir, 'SHA256SUMS'))) {
    const errs = verifyChecksums(dir);
    if (errs.length) fail(`SHA256SUMS verification failed: ${errs.join('; ')}`);
    log('SHA256SUMS verified');
  } else log('no SHA256SUMS next to the installer: checksum step skipped');

  const identifier = JSON.parse(readFileSync(join(ROOT, 'crates/app/tauri.conf.json'), 'utf8')).identifier;
  const work = mkdtempSync(join(tmpdir(), 'spiceconex-smoke-'));
  const inst = join(work, 'app');
  const started = [];
  const sentinel = dataDirSentinel(identifier, platform);
  let installed = null;
  try {
    installed = install(installer, inst, platform);
    log('installed to a temp per-user directory');
    const exe = findExe(inst, platform);
    if (!exe) fail('no application executable found after install');
    if (!installed.hasUninstaller) fail('no uninstaller found');
    log(`found ${basename(exe)} (${statSync(exe).size} bytes)`);

    const sc = run(exe, ['--self-check'], { timeout: 60000, env: { ...process.env, SPICECONEX_DEMO: '1' } });
    if (sc.status !== 0) fail(`--self-check exited ${sc.status}: ${(sc.stderr ?? '').slice(0, 300)}`);
    const merr = matchSelfCheck(sc.stdout ?? '', expectedCommandCount());
    if (merr.length) fail(merr.join('; '));
    log('--self-check output matched');
    for (const l of sc.stdout.split(/\r?\n/).filter(Boolean)) log(`  ${l}`);

    if (platform === 'win32') {
      const v = run('powershell.exe', ['-NoProfile', '-Command', '(Get-Item -LiteralPath $env:SMOKE_EXE).VersionInfo.ProductVersion'], { env: { ...process.env, SMOKE_EXE: exe } });
      const got = (v.stdout ?? '').trim();
      if (!got.startsWith(version)) fail(`installed product version "${got}" does not match ${version}`);
      log(`installed product version ${got}`);
    }

    if (opts.window) await launchWindow(exe, platform, opts.seconds, started);
    else log('window launch skipped (--no-window)');
  } finally {
    for (const c of started) killTree(c);
    let uerr = null;
    try {
      if (installed) installed.uninstall();
    } catch (e) {
      uerr = e;
    }
    rmSync(work, { recursive: true, force: true });
    const dataKept = existsSync(sentinel.file);
    sentinel.cleanup();
    if (uerr) throw uerr;
    if (existsSync(inst)) fail('install directory still exists after uninstall');
    if (!dataKept) fail('user data directory was touched by the uninstall');
    log('uninstalled: app files gone, user data untouched');
  }
  log('PASS');
}

if (fileURLToPath(import.meta.url) === process.argv[1]) {
  main(process.argv.slice(2)).catch((e) => {
    console.error(`smoke: FAIL: ${e.message}`);
    process.exit(1);
  });
}
