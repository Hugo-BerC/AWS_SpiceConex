# B3 checklist (node reachability diagnostics)
Status: implemented on branch `feat/b3-node-diagnostics`, owner items open and not blocking the merge. No agent used an AWS account, a credential or a real node for B3. Spec: `.kiro/specs/node-diagnostics/`. AWS fields: `docs/aws/b3-node-diagnostics.md`.
## B3 sandbox checks
Run in a sandbox account with the MVP policy. Record what AWS returns in the table at the end. Do not paste account IDs, ARNs or tokens into the repository. Use `123456789012`-style values. The expectation column is what the app assumes today. A different observation is a backlog item, not a failure of the merge.
| # | Check | Expected observation |
|---|---|---|
| 1 | Load the fleet with a stopped instance, a terminated instance that is still listed and a running instance with no instance profile. Open "Why not reachable?" for each | `State transition reason` shows the text AWS returns (it may be empty and is then not shown). `Instance profile` is absent for the profile-less instance. |
| 2 | Stop the SSM Agent on a running node and reload the fleet after some minutes | `Last ping (UTC)` stops advancing. Record the time until `PingStatus` becomes `ConnectionLost`. The app applies no threshold. |
| 3 | Stop an EC2 instance that SSM still lists and reload the fleet | Record the `PingStatus` AWS reports. The app shows the instance state and the ping status side by side and states no expectation. |
| 4 | Load a Windows node | Record the agent version text and the `PlatformType`. A version the app cannot parse gives `Unknown`, never `Problem`. |
| 5 | Load a hybrid (`mi-`) node | Record whether `IamRole` is returned. The app does not use it. The hybrid node shows one `Note` and no instance state. |
## Results
| Date | Check | What AWS returned | Follow-up |
|---|---|---|---|