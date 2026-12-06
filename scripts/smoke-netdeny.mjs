// Smoke for the B54 harness on the current OS. On Linux it runs the probe inside a network
// namespace (needs passwordless sudo, as on GitHub-hosted runners); elsewhere the harness must
// refuse with exit code 3, which is the documented "not supported" answer.
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const out = (s) => process.stdout.write(`${s}\n`);
const args = ['scripts/run-no-network.mjs', process.execPath, 'scripts/netdeny-probe.mjs'];
const r = spawnSync(process.execPath, args, { cwd: root, encoding: 'utf8', shell: false });
out(`${r.stdout ?? ''}${r.stderr ?? ''}`.trim());
if (process.platform === 'linux') {
  if (r.status !== 0) {
    out(`FAIL: probe inside the namespace exited ${r.status}`);
    process.exit(1);
  }
  out('netdeny: PASS inside a Linux network namespace');
} else {
  if (r.status !== 3) {
    out(`FAIL: expected exit 3 on ${process.platform}, got ${r.status}`);
    process.exit(1);
  }
  out(`netdeny: harness correctly reports "not supported" on ${process.platform} (exit 3); the namespace proof runs on the Linux CI leg`);
}
