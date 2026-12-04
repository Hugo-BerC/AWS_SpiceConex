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
};

function callsInAdapter() {
  const src = read('crates/aws/src/sdk.rs');
  return [...src.matchAll(/client\s*\.\s*([a-z_0-9]+)\s*\(\s*\)/g)].map((m) => m[1]);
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

test('no session SDK call exists in crates/aws until layer B wires it', () => {
  const src = read('crates/aws/src/sdk.rs') + read('crates/aws/src/lib.rs');
  assert.doesNotMatch(src, /\.(start_session|terminate_session|resume_session|send_command)\(\)/);
});

test('actions derived from calls equal the ReadFleet policy statement', () => {
  const derived = [...new Set(callsInAdapter().map((c) => OPERATIONS[c]).filter(Boolean))].sort();
  assert.deepEqual(derived, readFleetActions());
});

test('ACTIONS_USED in crates/aws equals the ReadFleet policy statement', () => {
  const src = read('crates/aws/src/sdk.rs');
  const block = /ACTIONS_USED:\s*&\[&str\]\s*=\s*&\[([^\]]*)\]/.exec(src);
  assert.ok(block, 'ACTIONS_USED found');
  const listed = [...block[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]).sort();
  assert.deepEqual(listed, readFleetActions());
});
