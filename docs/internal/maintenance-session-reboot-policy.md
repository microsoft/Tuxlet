# M1 active-session and reboot policy review

**Status:** Proposed review input; no human decision recorded.
**Audience:** Tuxlet Team decision-maker, maintenance implementers and validation owners.
**Tracking:** [Decision issue #29](https://github.com/microsoft/Tuxlet/issues/29),
under [follow-up tracker #28](https://github.com/microsoft/Tuxlet/issues/28).

## Decision requested

Review the candidate policy below, nominate a responsible human decision-maker,
and record their outcome in #29. No numeric thresholds are selected here.
The recommendation is to let session holds expire into **human escalation, not
automatic forced restart**, including for urgent updates.

This note supports a decision; it is not the pilot's behavioral specification
or an implementation authorization. The
[execution ADR](../adr/2026-12-09-maintenance-operator-execution.md) remains
proposed. The [source discussion](https://github.com/microsoft/Tuxlet/pull/27#discussion_r4877055754)
leaves urgency and `wall` notifications undecided. No deployment or live trial
is authorized.

## Existing proposal and its limits

The execution ADR proposes installing selected non-kernel updates with
`NeverReboot`, then checking interactive SSH sessions immediately before a
controlled restart. Active or unknown session state holds the restart.
An SSH session therefore defers the **restart**, not the selected update
installation. Installation itself can disrupt running applications; this is
not a promise of interruption-free patching.

The [M1 operator workstream](roadmap/tdcv2-milestone-1.md#65-operator-without-the-laptop)
proposes holding reboots during active SSH sessions.
The check and restart are not atomic. Neither the existing proposal nor this
candidate protects all detached, non-interactive or background work.

## Candidate policy for review

All behavior in this section and the scenarios below is proposed, not accepted.
Timing symbols are review inputs, not executable configuration or defaults.
Missing or unapproved values do not grant permission to restart.

### Urgency and maximum deferral

| Candidate level | Intended use | Active-session deferral | At expiry |
| --- | --- | --- | --- |
| Routine | Normal scheduled maintenance | Hold restart up to reviewed duration `D_routine` | Record overdue state and escalate to the operating owner; continue holding while sessions are active or unknown |
| Urgent | An update explicitly designated urgent by an authorized policy owner | Hold restart up to separately reviewed duration `D_urgent` | Escalate as urgent; do not infer forced-restart permission |

Review `D_urgent <= D_routine`; no numeric value or urgency classification
mechanism is chosen. A guest message, package label or job retry alone cannot
authorize a change of urgency. Both levels retain plan trust, eligibility,
ownership, coordination and maintenance-window checks.

The deferral clock starts at the first successful observation that a restart
is required and is held by active or unknown session state. Persist that time
for the VM's pending restart across ticks and job restarts. A new SSH login,
repeated patch attempt or warning does not reset it. If urgency changes through
an approved path, evaluate its duration against the same start time.
Measure elapsed UTC time, including time outside maintenance windows.
If the start time cannot be recovered, report unknown state and hold the
restart rather than granting a fresh allowance.

Expiry is an escalation deadline, not a promise that the host will have
restarted by then. Keep the pending restart and overdue state visible until
assessment confirms the restart is no longer needed. Record a restart request
separately from confirmed completion.

### Session detection

Use three results: **active**, **clear**, and **unknown**. An open interactive
SSH session counts as active even when the shell has no recent input; do not
substitute CPU utilization, shell idle time or the SSH listening port.

Candidate guest detection uses login accounting (for example, `who`) correlated
with the SSH session process and terminal. Validate the exact detector against
the selected Linux image before adopting it. A successful empty listing alone
is insufficient if that image does not reliably register SSH logins.
Missing tools, inaccessible accounting, ambiguous process correlation, malformed
output, guest-agent failure or timeout produce unknown, not clear.
Raw usernames, client addresses, process arguments and terminal content are not
needed in the operator record.

Repeat detection after the warning lead time and immediately before requesting
restart. Active or unknown at either check holds the restart. There remains a
race for a new login after the final check; M1 does not close admission to SSH.
Non-PTY SSH commands, detached `tmux`/`screen` work without an attached session,
and other background jobs are outside the protection claim. The human reviewer
must accept or revise that boundary.

### Warnings and restart conditions

Propose guest-local `wall` notifications at these points:

- On the first active-session hold, report the observed installation outcome,
  that a restart is pending, and that it is being held. Include urgency and the
  escalation deadline, not a claim that restart is imminent.
- Before a planned controlled restart, announce the earliest restart time with
  reviewed lead time `L`. Wait until that time, then recheck sessions and all
  restart gates. A scheduled tick is not a substitute for the lead time.
- At deferral expiry, state that the restart remains pending and the operating
  owner is being notified. Do not announce a forced restart.

Use a correlation reference, UTC timestamps, urgency, the reason for the notice,
the user action (save work and disconnect when ready), and an approved contact
route. Do not include secrets, raw patch output or other users' session details.
If the contact route or timing is unapproved, record that blocker.
Deduplicate repeated notices for the same pending restart; reminder frequency
and any renewed warning require reviewed timing rather than per-tick spam.

Record a `wall` attempt and its result separately from user receipt. Successful
command execution does not prove that a person saw the message: terminal
settings, disconnected users and non-PTY clients can prevent delivery.
Propose holding restart on warning-command failure or unknown outcome.
If no sessions are present, attempt the pre-restart broadcast anyway; record
that there were no detected recipients without claiming delivery.

Restart is eligible only when it is still needed, the warning lead time has
elapsed, session state is clear, and all existing maintenance gates still pass.
If the window ends before those conditions hold, defer to a later eligible
window and issue a new pre-restart warning there. Do not reuse a stale warning
as permission for an unannounced restart.

**Forced restart:** propose no autonomous forced restart in M1. Neither elapsed
deferral nor urgent classification overrides an active or unknown session.
An emergency override would require a separately reviewed authorization path,
scope, warning policy, audit evidence and validation. This note does not create
such a path or authorize an out-of-band manual restart.

### Observable decisions

Keep the following candidate evidence in the hosting subscription, under the
[state and identity proposal](../adr/2026-12-09-maintenance-state-and-identity.md):

- VM and operation references, policy revision, urgency and its authorization
  reference; observed restart requirement and observation time.
- Session result, observation time, detector version and bounded failure reason;
  pending-restart start time, escalation deadline and warning eligibility time.
- Notice kind, attempt time and command outcome; escalation state and contact
  attempt outcome, with failed notification kept visible.
- Decision and reason (held-active, held-unknown, warning-pending, overdue,
  outside-window or restart-requested), followed by observed restart outcome.

These are review inputs, not a new record schema. Storage or coordination
failure blocks new mutating work as the existing proposal describes.
Do not silently treat an unavailable audit record, failed escalation or a
restart marker as a successful notification or completed restart.

## Candidate validation scenarios

Use approved timing values and a controlled clock for automated tests.
No scenario below has been executed or proves runtime behavior.

| Scenario | Inputs or transition | Expected candidate outcome |
| --- | --- | --- |
| Idle host | Restart required; detector clear; valid window | Broadcast pre-restart notice, wait `L`, recheck gates and sessions, request restart once; distinguish request from observed completion |
| No restart needed | Successful assessment says no restart required | No reboot warning or restart; close a prior pending-restart state only with that evidence |
| Open SSH shell | Interactive SSH session remains connected but idle | Install only the allowed updates with `NeverReboot`; hold restart and record active state |
| Unknown sessions | Detector timeout, missing tool, ambiguous output or unreliable login accounting | Hold restart and record the precise failure; never report clear from missing evidence |
| First hold warning | Active session causes first hold | Broadcast pending-restart notice with urgency and escalation deadline, not an imminent-reboot claim; repeated ticks do not duplicate it |
| Warning failure | `wall` missing, fails or has an unknown outcome | Record warning failure and hold restart; successful retry still observes full `L` |
| Boundary before restart | Clear host at `L` minus a positive interval, then at `L` | No early restart; at `L`, restart is eligible only after fresh session and gate checks |
| Session during warning | SSH session opens after warning but before final check | Hold restart; retain the original deferral start if already set |
| Deferral boundary | Active session just before, then exactly at the approved `D` deadline | Hold in both cases; at the deadline record overdue state and attempt escalation, without a forced restart |
| Retry and recovery | New login, later tick or job restart while restart is pending | Preserve the deferral start and notices; unavailable persisted state holds restart and reports unknown |
| Urgent update | Authorized urgent classification, including escalation from routine | Use `D_urgent` from the same start time; warn and escalate without bypassing session or trust gates |
| Window expires | Warning lead time or session hold extends beyond the window | No restart outside the window; warn again in a later eligible window |
| No visible warning | `wall` succeeds but terminal does not display it | Record command success only, not acknowledged receipt; document the delivery limitation |
| Protection boundary | Non-PTY command or detached workload remains | Do not claim it is protected by interactive-session detection; validate and disclose the detector's limits |
| Lost outcome | Restart request response or final audit write is lost | Report unconfirmed outcome; reconcile before another restart attempt, not blind replay |

Automated policy tests and controlled guest tests would cover timing, parsing,
warning failures and recovery. Later, separately authorized live tests must
exercise the actual SSH detector, `wall`, Azure identity, restart effect,
records and cleanup on disposable VMs. Passing local tests alone is not M1
acceptance.

## Human outcome and follow-through

| Review item | Recorded outcome |
| --- | --- |
| Responsible human decision-maker | Not yet named; Tuxlet Team to nominate in #29 |
| Overall policy | Pending; no approval or rejection recorded |
| `D_routine`, `D_urgent`, `L` and reminder timing | Unselected; require explicit human review |
| Urgency designation, operating owner and escalation/contact route | Pending ownership and authorization decisions |
| Detection limitations and no-forced-restart recommendation | Pending acceptance or revision |
| Implementation and validation tracking | Explicitly deferred pending policy approval and pilot artifact review; #29 remains the decision follow-up under #28 |

The human outcome should identify the approver, date, exact reviewed revision,
accepted values, rejected alternatives and any scope limitations. Approval of
this note would not accept the originating ADRs, their shared-core exception,
deployment, or M1 completion.

After approval, reconcile the authoritative `specs/NNN-<name>/` pilot artifacts
through their human review gates. They are absent from this checkout; the
execution ADR links historical experiment artifacts, not an approved current
implementation contract. Do not create a parallel `docs/specs` specification.
Link the approved policy's implementation and validation from #29 to the
appropriate pilot story or phase Issue, labelled `spec-work`, and its
`tasks.md` section. Do not mirror the scenarios as individual task Issues.
Until that review and tracking exist, the policy decision and runtime evidence
remain incomplete.
