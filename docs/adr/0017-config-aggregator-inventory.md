# ADR-0017: Inventory through an AWS Config aggregator

- Status: Accepted (owner request, 2026-12-14, in force when the PR merges). Extends ADR-0016 with one more read-only module and reverses the "no inventory" line for it only. ADR-0002 (Flow Logs) and the other rejections of ADR-0016 decision 6 stay in force.
- Date: 2026-12-14
- Details: `docs/08-backlog.md` (B84), `docs/17-roadmap.md` (M15), `docs/19-user-guide.md` section 22

## Context

The owner asks for an Inventory area: choose the profile of the account where AWS Config is delegated (the delegated administrator or aggregator account), choose an aggregator, choose a resource type and optionally an account, and list the resources with their fields through Config advanced query. B17 (SSM Inventory explorer) stays rejected: this module reads AWS Config, which already holds the multi-account data, and needs no Resource Data Sync.

## Decision

1. **Own context.** Inventory has a context of its own (profile and region of the aggregator account), separate from the context bar. The backend runs a second `ContextService` for it, so the rules of ADR-0008 apply unchanged: identity from `sts:GetCallerIdentity`, account, region and principal always visible in the Inventory header, credentials in memory only, and a change of that context clears every inventory row and drops late answers by generation. The main context is not touched, and the main context does not clear Inventory.
2. **Calls.** Read-only, Inspect class, read client with the standard retry (throttling is retried): `DescribeConfigurationAggregators`, `GetAggregateDiscoveredResourceCounts` (grouped by `RESOURCE_TYPE`, then by `ACCOUNT_ID` and `AWS_REGION` with the type as filter, so the dropdowns list only what exists, with counts), `SelectAggregateResourceConfig` (pages of 100, next token kept in the backend) and `GetAggregateResourceConfig` for the detail. No audit record, like the other Inspect modules.
3. **The query is built by the backend.** The UI sends the aggregator, the resource type, an optional account and region, a row limit and the column paths. It sends no SQL. Resource type must match `AWS::<Service>::<Type>` (ASCII letters and digits), the account 12 digits, the region the region pattern, the aggregator `[A-Za-z0-9_-]{1,256}`, a column `configuration.<key>[.<key>]`. Quotes and keywords cannot reach the query text. The query that ran is shown read-only.
4. **Columns are projected in the backend (deviation from the brief).** The query always selects `resourceId, resourceName, resourceType, accountId, awsRegion, availabilityZone, resourceCreationTime, arn, tags, configuration`. The backend keeps the loaded rows (capped, default 5000, range 100 to 20000) and returns only the columns the screen shows. Choosing other fields is a local re-projection with no AWS call. Putting the fields in `SELECT` was rejected: every column change would re-run the query, Config refuses identifiers that differ only in case, and the offered fields come from the rows anyway.
5. **Detail by row index (deviation from the brief).** The detail uses `GetAggregateResourceConfig`, not `BatchGetAggregateResourceConfig`: the batch call returns `BaseConfigurationItem`, which has no tags and no relationships. The UI sends only the row index. The backend builds the resource identifier from its own loaded row, so no resource ID crosses the boundary. When Config refuses the item (denied, not discovered, oversized), the row from the query is shown with the reason.
6. **Untrusted text.** Names, tags and configuration are AWS data: every string and key passes `core::redact`, the screen renders text nodes only (a small in-repo JSON viewer, no new UI dependency), configuration content is never logged, CSV cells that start with `=`, `+`, `-` or `@` get a leading quote. Export uses a local blob download or the clipboard; the app gains no file system permission.
7. **Profile picker.** The profile list keeps its source (`aws configure list-profiles`, sorted). One typeable combobox serves the context bar and Inventory.
8. As in ADR-0016 decision 4, no IAM policy files or permission analysis. A denied call shows the denied action for that step and the rest keeps working.

## Consequences

- New dependency `aws-sdk-config` (same feature set as the other SDK crates).
- Seven new commands, each validated at the boundary (`docs/10-architecture.md` section 6 rules).
- Loaded rows use backend memory bounded by the row limit. The UI holds only the projected text.
- Redaction can mask long identifier-like values (40 or more characters of the base64 set) inside configuration items, as in the other modules.
