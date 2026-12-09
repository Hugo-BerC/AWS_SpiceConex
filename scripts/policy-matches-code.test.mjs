// Policy equals code: the IAM actions in policies/ match the AWS calls made by crates/aws (0 extra, 0 missing).
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => readFileSync(join(root, p), 'utf8');

// SDK client method -> IAM action. `null` means the call needs no permission (sts:GetCallerIdentity).
const OPERATIONS = {
  get_caller_identity: null,
  describe_instance_information: 'ssm:DescribeInstanceInformation',
  describe_instances: 'ec2:DescribeInstances',
  start_session: 'ssm:StartSession',
  terminate_session: 'ssm:TerminateSession',
  send_command: 'ssm:SendCommand',
  describe_document: 'ssm:DescribeDocument',
  list_commands: 'ssm:ListCommands',
  list_command_invocations: 'ssm:ListCommandInvocations',
  get_command_invocation: 'ssm:GetCommandInvocation',
  cancel_command: 'ssm:CancelCommand',
};
// Run Command (M8): the calls made by crates/aws/src/run_command.rs.
const RUN_COMMAND_ACTIONS = [
  'ssm:SendCommand',
  'ssm:DescribeDocument',
  'ssm:ListCommands',
  'ssm:ListCommandInvocations',
  'ssm:GetCommandInvocation',
  'ssm:CancelCommand',
].sort();

function callsInSource(src) {
  return [...src.matchAll(/client\s*\.\s*([a-z_0-9]+)\s*\(\s*\)/g)].map((m) => m[1]);
}

// MVP calls: sdk.rs. Run Command calls: run_command.rs.
function callsInAdapter() {
  return callsInSource(read('crates/aws/src/sdk.rs'));
}
function callsInRunCommand() {
  return callsInSource(read('crates/aws/src/run_command.rs'));
}
function readFleetActions() {
  const policy = JSON.parse(read('policies/mvp-least-privilege.json'));
  const stmt = policy.Statement.find((s) => s.Sid === 'ReadFleet');
  assert.ok(stmt, 'ReadFleet statement exists');
  return [stmt.Action].flat().sort();
}

test('every SDK call in crates/aws is a known read operation', () => {
  const calls = callsInAdapter();
  assert.ok(calls.length >= 3, `found calls: ${calls.join(', ')}`);
  for (const c of calls) assert.ok(c in OPERATIONS, `unexpected SDK call: ${c}`);
});

function policyActions(file) {
  const policy = JSON.parse(read(file));
  return new Set(policy.Statement.flatMap((s) => [s.Action].flat()));
}
const SESSION_ACTIONS = ['ssm:StartSession', 'ssm:TerminateSession'];
test('only the known operations are called, and resume_session never is', () => {
  const src = read('crates/aws/src/sdk.rs') + read('crates/aws/src/lib.rs') + read('crates/aws/src/run_command.rs');
  assert.doesNotMatch(src, /\.resume_session\(\)/);
});
test('actions derived from calls equal ReadFleet plus the two session actions', () => {
  const derived = [...new Set(callsInAdapter().map((c) => OPERATIONS[c]).filter(Boolean))].sort();
  assert.deepEqual(derived, [...readFleetActions(), ...SESSION_ACTIONS].sort());
});
test('the MVP policy grants StartSession and TerminateSession', () => {
  const granted = policyActions('policies/mvp-least-privilege.json');
  for (const a of SESSION_ACTIONS) assert.ok(granted.has(a), `${a} in the MVP policy`);
});
test('the sessions and tunnels policies grant the session actions', () => {
  for (const f of ['policies/sessions-least-privilege.json', 'policies/tunnels-least-privilege.json']) {
    const granted = policyActions(f);
    for (const a of SESSION_ACTIONS) assert.ok(granted.has(a), `${a} in ${f}`);
  }
});
test('ACTIONS_USED in crates/aws equals ReadFleet plus the two session actions', () => {
  const src = read('crates/aws/src/sdk.rs');
  const block = /ACTIONS_USED:\s*&\[&str\]\s*=\s*&\[([^\]]*)\]/.exec(src);
  assert.ok(block, 'ACTIONS_USED found');
  const listed = [...block[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]).sort();
  assert.deepEqual(listed, [...readFleetActions(), ...SESSION_ACTIONS].sort());
});// Plugin-side actions: the Session Manager plugin, not crates/aws, calls these with the session
// credentials. They are allowed explicitly and never called through the SDK adapter.
const PLUGIN_SIDE = ['ssm:ResumeSession', 'ssmmessages:OpenDataChannel'];
const POLICY_FILES = [
  'policies/mvp-least-privilege.json',
  'policies/sessions-least-privilege.json',
  'policies/tunnels-least-privilege.json',
];
test('MVP policy actions equal the SDK calls plus the plugin-side actions (0 extra, 0 missing)', () => {
  const derived = [...new Set(callsInAdapter().map((c) => OPERATIONS[c]).filter(Boolean))];
  assert.deepEqual([...policyActions(POLICY_FILES[0])].sort(), [...derived, ...PLUGIN_SIDE].sort());
});
test('the sessions and tunnels policies together with ReadFleet equal the MVP actions', () => {
  const union = new Set([...readFleetActions(), ...policyActions(POLICY_FILES[1]), ...policyActions(POLICY_FILES[2])]);
  assert.deepEqual([...union].sort(), [...policyActions(POLICY_FILES[0])].sort());
});
test('each per-capability policy uses only session actions and the plugin-side ones', () => {
  for (const f of POLICY_FILES.slice(1)) {
    assert.deepEqual([...policyActions(f)].sort(), [...SESSION_ACTIONS, ...PLUGIN_SIDE].sort(), f);
  }
});
test('sdk.rs makes no Run Command call and run_command.rs makes no other call', () => {
  for (const c of callsInAdapter()) assert.ok(!RUN_COMMAND_ACTIONS.includes(OPERATIONS[c]), `sdk.rs calls ${c}`);
  for (const c of callsInRunCommand()) assert.ok(RUN_COMMAND_ACTIONS.includes(OPERATIONS[c]), `unexpected call in run_command.rs: ${c}`);
});

test('Run Command: policy actions equal the SDK calls and RUN_COMMAND_ACTIONS (0 extra, 0 missing)', () => {
  const derived = [...new Set(callsInRunCommand().map((c) => OPERATIONS[c]))].sort();
  assert.deepEqual(derived, RUN_COMMAND_ACTIONS);
  assert.deepEqual([...policyActions('policies/run-command-least-privilege.json')].sort(), derived);
  const block = /RUN_COMMAND_ACTIONS:\s*&\[&str\]\s*=\s*&\[([^\]]*)\]/.exec(read('crates/aws/src/run_command.rs'));
  assert.ok(block, 'RUN_COMMAND_ACTIONS found');
  assert.deepEqual([...block[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]).sort(), derived);
});
