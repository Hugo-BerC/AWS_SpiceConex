// B54: run a program with no network (Linux only). Starts it in a new network namespace that has
// only a down loopback interface, so every connection attempt fails at once. The program keeps the
// uid and gid of the caller (files it writes belong to the CI user, not to root).
// Usage: node scripts/run-no-network.mjs <program> [args...]
// Exit codes: 3 = not supported on this OS, 2 = usage error, otherwise the program's own code.
// The command is an argument vector. No shell string is ever built.
import { spawnSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

export const NOT_SUPPORTED = 3;

/** The argv that runs `argv` inside a new network namespace. Pure, so it can be tested anywhere. */
export function wrapArgv(argv, uid, gid) {
  if (!Array.isArray(argv) || argv.length === 0 || argv.some((a) => typeof a !== 'string' || a === '')) {
    throw new Error('usage: run-no-network.mjs <program> [args...]');
  }
  // `sudo -n` never prompts: if it needs a password the step fails instead of hanging.
  return ['sudo', '-n', 'unshare', '--net', '--', 'setpriv', `--reuid=${uid}`, `--regid=${gid}`, '--init-groups', '--', ...argv];
}

export function run(argv, platform = process.platform, uid = process.getuid?.(), gid = process.getgid?.()) {
  if (platform !== 'linux') {
    process.stderr.write(`run-no-network: not supported on ${platform} (Linux network namespaces only)\n`);
    return NOT_SUPPORTED;
  }
  let wrapped;
  try {
    wrapped = wrapArgv(argv, uid, gid);
  } catch (e) {
    process.stderr.write(`${e.message}\n`);
    return 2;
  }
  const r = spawnSync(wrapped[0], wrapped.slice(1), { stdio: 'inherit', shell: false });
  if (r.error) {
    process.stderr.write(`run-no-network: cannot start: ${r.error.message}\n`);
    return 1;
  }
  return r.status ?? 1;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exit(run(process.argv.slice(2)));
}
