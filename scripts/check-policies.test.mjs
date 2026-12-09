import assert from 'node:assert/strict';
import test from 'node:test';
import { checkAll, checkPolicy } from './check-policies.mjs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ok = (statement) => JSON.stringify({ Version: '2012-10-17', Statement: [statement] });
const base = { Sid: 'S', Effect: 'Allow', Action: 'ssm:StartSession', Resource: 'arn:aws:ec2:REGION:ACCOUNT_ID:instance/*' };

test('the repository policies pass', () => {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  const { files, problems } = checkAll(root);
  assert.equal(files.length, 4);
  assert.deepEqual(problems, []);
});

test('a clean statement passes', () => assert.deepEqual(checkPolicy('p', ok(base)), []));

const violations = [
  ['invalid JSON', '{', /invalid JSON/],
  ['wrong version', JSON.stringify({ Version: '2008-10-17', Statement: [base] }), /Version/],
  ['real account id', ok({ ...base, Resource: 'arn:aws:ec2:us-east-1:123456789012:instance/*' }), /12-digit/],
  ['star action', ok({ ...base, Action: '*' }), /wildcard/],
  ['service star action', ok({ ...base, Action: 'ssm:*' }), /wildcard/],
  ['unreviewed action', ok({ ...base, Action: 'ssm:SendAutomationSignal' }), /not reviewed/],
  ['PassRole without condition', ok({ ...base, Action: 'iam:PassRole' }), /PassedToService/],
  ['star resource for a session action', ok({ ...base, Resource: '*' }), /Resource "\*"/],
  ['deny effect', ok({ ...base, Effect: 'Deny' }), /Effect/],
  ['NotAction', ok({ ...base, NotAction: 'ssm:Foo' }), /NotAction/],
];
for (const [name, text, re] of violations) {
  test(`seeded violation: ${name}`, () => {
    const problems = checkPolicy('p', text);
    assert.ok(problems.some((p) => re.test(p)), `${name}: ${problems.join(' | ')}`);
  });
}

test('star resource is fine for the two fleet reads', () => {
  const s = { ...base, Action: ['ssm:DescribeInstanceInformation', 'ec2:DescribeInstances'], Resource: '*' };
  assert.deepEqual(checkPolicy('p', ok(s)), []);
});