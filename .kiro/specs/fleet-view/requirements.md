# Requirements: Fleet view with honest readiness (F3)

Scope: MVP item 3; criteria 3, 4. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Fleet data

- WHEN the fleet loads THE SYSTEM SHALL page all `DescribeInstanceInformation` results and join EC2 details by instance ID.

Acceptance criteria:

**1.1** A stubbed 1,000-node response across pages of 50 yields 1,000 rows and exactly 20 SSM calls (test `fleet_paginates_1000`).

**1.2** EC2 lookups use batches of at most 100 IDs: 1,000 nodes cause at most 10 `DescribeInstances` calls (test `ec2_batches_of_100`).

**1.3** Rows for `mi-` IDs have no EC2 fields and render with managed-node fields only (test `hybrid_node_row`).

**1.4** A running EC2 instance absent from SSM appears as "Not managed" with a cause checklist (test `unmanaged_instance_listed`).

## Requirement 2: Readiness

- THE SYSTEM SHALL compute Ready, Not ready (with cause) or Unknown.

Acceptance criteria:

**2.1** PingStatus Online maps to Ready, ConnectionLost to Not ready with cause, and SSM AccessDenied to Unknown with actions enabled (3 tests).

**2.2** The banner after AccessDenied names the denied action `ssm:DescribeInstanceInformation`.

## Requirement 3: Search and display

- THE SYSTEM SHALL search by name, ID, IP and tag value, filter by tag, and show the API call count.

Acceptance criteria:

**3.1** Search over 1,000 rows returns in under 100 ms on CI hardware (benchmark test with threshold).

**3.2** The call counter equals the number of fake API invocations in the same test.

**3.3** Rows with hostile names (`<img onerror=x>`) render as text (UI test).

