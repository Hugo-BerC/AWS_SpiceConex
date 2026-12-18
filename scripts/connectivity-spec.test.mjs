// B2 connectivity preset: checks that need no running app (spec connectivity-preset 5.7, 6.7, 7.1).
// The policy and the AwsApi trait did not change, the docs have their entries, and ADR-0015 exists and
// is linked from ADR-0014.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const read = (p) => readFileSync(join(root, p), 'utf8');
const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();

// The git blob id of policies/run-command-least-privilege.json on main when B2 started.
const POLICY_BLOB = '7c01d575c8702b314b68ec2082b0ec3482ed4719';
const POLICY = 'policies/run-command-least-privilege.json';

test('policy_file_hash_equals_origin_main', () => {
  assert.equal(git('rev-parse', `HEAD:${POLICY}`), POLICY_BLOB, 'the committed policy changed');
  assert.equal(git('diff', '--name-only', 'HEAD', '--', POLICY), '', 'the policy has uncommitted changes');
  let main = null;
  try {
    main = git('rev-parse', `origin/main:${POLICY}`);
  } catch {
    // No origin/main ref (a shallow checkout): the pinned blob id above is the check.
  }
  if (main !== null) assert.equal(main, git('rev-parse', `HEAD:${POLICY}`), 'policy differs from origin/main');
});

test('aws_api_method_list_snapshot', () => {
  const ports = read('crates/core/src/ports.rs');
  const start = ports.indexOf('pub trait AwsApi');
  assert.ok(start >= 0);
  const end = ports.indexOf('\n}', start);
  const body = ports.slice(start, end);
  const methods = [...body.matchAll(/^\s{4}(?:async )?fn (\w+)/gm)].map((m) => m[1]);
  // Every AwsApi method, in order. A new AWS call shows up here in review.
  assert.deepEqual(methods, [
    'caller_identity',
    'describe_instance_information',
    'describe_instances',
    'start_session',
    'terminate_session',
    'describe_document',
    'send_command',
    'list_commands',
    'list_command_invocations',
    'get_command_invocation',
    'cancel_command',
    'describe_db_instances',
    'describe_db_clusters',
    'describe_efs_file_systems',
    'describe_fsx_file_systems',
    'describe_efs_mount_targets',
    'describe_efs_access_points',
    'describe_fsx_volumes',
    'describe_fsx_svms',
    'list_hosted_zones',
    'get_hosted_zone_vpcs',
    'list_record_sets',
    'list_route53_profiles',
    'list_resolver_rules',
    'list_resolver_endpoints',
    'list_ecs_clusters',
    'list_ecs_services',
    'list_ecs_tasks',
    'list_eks_clusters',
    'list_eks_nodegroups',
    'list_eks_fargate_profiles',
    'list_eks_addons',
    'describe_volumes',
    'describe_region_volumes',
    'put_dashboard',
    'delete_dashboard',
    'describe_instance_facts',
    'describe_image',
    'describe_instance_volumes',
    'describe_security_groups',
    'describe_subnets',
    'describe_instance_addresses',
    'describe_instance_status',
    'get_instance_recommendation',
    'get_volume_recommendations',
    'list_cloudfront_distributions',
    'list_acm_certificates',
    'describe_acm_certificate',
    'list_dynamodb_tables',
    'describe_dynamodb_table',
    'dynamodb_table_extras',
    'list_s3_buckets',
    's3_bucket_region',
    's3_bucket_detail',
    'get_metric_data',
    'describe_config_aggregators',
    'aggregate_resource_counts',
    'select_aggregate_resource_config',
    'get_aggregate_resource_config',
    'list_automation_documents',
    'describe_automation_document',
    'list_command_documents',
    'describe_command_document',
    'start_automation_execution',
    'get_automation_execution',
    'describe_automation_step_executions',
    'list_automation_executions',
    'stop_automation_execution',
  ]);
});

test('user_guide_and_troubleshooting_have_connectivity_entries', () => {
  const guide = read('docs/19-user-guide.md');
  assert.match(guide, /^## \d+\. Connectivity check$/m);
  const trouble = read('docs/20-troubleshooting.md');
  for (const heading of [
    'Connectivity check: tool missing',
    'Connectivity check: UNKNOWN',
    'Connectivity check: NO_RESULT',
    'Connectivity check: TIMEOUT or REFUSED and the node firewall',
  ]) {
    assert.ok(trouble.includes(`## ${heading}`), heading);
  }
  const backlog = read('docs/08-backlog.md');
  assert.match(backlog, /\| B2 \| Connectivity preset[^\n]*DONE/);
  assert.ok(read('docs/release/m8-checklist.md').includes('## Connectivity preset: real node tools (B2)'));
});

test('adr_0015_exists_and_adr_0014_links_it', () => {
  const adr = read('docs/adr/0015-fixed-script-presets.md');
  for (const part of ['- Status:', '## Context', '## Options', '## Decision', '## Consequences']) {
    assert.ok(adr.includes(part), part);
  }
  const header = read('docs/adr/0014-execute-mode-without-typed-confirmation.md').split('\n').slice(0, 8).join('\n');
  assert.ok(header.includes('0015-fixed-script-presets.md'), 'ADR-0014 header links ADR-0015');
});

test('script_is_lf_and_pinned_by_the_rust_test', () => {
  const script = readFileSync(join(root, 'crates/core/data/connectivity-linux-v1.sh'), 'utf8');
  assert.ok(!script.includes('\r'), 'the script has CR characters');
  assert.ok(script.split('\n').length <= 81);
});