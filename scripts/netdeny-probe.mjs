// Proof that scripts/run-no-network.mjs really removes the network (B54). Run it INSIDE the harness:
//   node scripts/run-no-network.mjs node scripts/netdeny-probe.mjs
// Passes when the only network interface is loopback and a TCP connect to a documentation address
// (192.0.2.1, RFC 5737) fails at once with "network unreachable". No packet leaves the machine
// when it passes. Outside the harness it would hang or fail differently, which is why it checks
// the interface list first.
import { networkInterfaces } from 'node:os';
import { connect } from 'node:net';

const out = (s) => process.stdout.write(`${s}\n`);
const external = Object.entries(networkInterfaces()).filter(([, addrs]) => (addrs ?? []).some((a) => !a.internal));
if (external.length > 0) {
  out(`FAIL: external interfaces are present: ${external.map(([n]) => n).join(', ')}`);
  process.exit(1);
}
const started = Date.now();
const socket = connect({ host: '192.0.2.1', port: 9 });
socket.setTimeout(3000);
socket.on('connect', () => {
  out('FAIL: connected to 192.0.2.1:9');
  process.exit(1);
});
socket.on('timeout', () => {
  out('FAIL: the connect attempt hung (no namespace?)');
  process.exit(1);
});
socket.on('error', (e) => {
  const ms = Date.now() - started;
  const ok = e.code === 'ENETUNREACH' && ms < 2000;
  out(`${ok ? 'PASS' : 'FAIL'}: connect to 192.0.2.1:9 failed with ${e.code} after ${ms} ms, interfaces: ${Object.keys(networkInterfaces()).join(', ') || 'none'}`);
  process.exit(ok ? 0 : 1);
});
