# Orchestrator mode

## Goal

Let one agent session act as an **orchestrator**: it plans, briefs, merges,
and talks to the user, while spawned **worker** agents do all the coding.
The orchestrator never edits files itself, and herdmux enforces that rather
than leaving it to the prompt.

herdmux already has most of the moving parts: `agent spawn / prompt / wait /
read`, `@pane_spawned_by`, `--desc` tags, worktrees, and the `tmux-agents`
skill. This spec adds the missing layer: enforcement, a task ledger, a fixed
brief/handoff contract, verification, push-based results, and human
approval.

## Use cases

One design serves all three. None is a special mode.

1. **Long goal.** One goal split into 3–8 tasks over hours, with a
   review/integrate loop. Needs the ledger.
2. **Quick fan-out.** "Fix these 4 failing tests in parallel", done in
   minutes. A small goal whose integration branch is the current branch.
3. **Always-on lead.** One orchestrator pane per repo that the user sends
   work to all day. An orchestrator that is never closed, holding several
   goals. Needs the inbox.

## Out of scope

- Codex or OpenCode as the orchestrator (they can be workers).
- Converting an already-running session into an orchestrator.
- Workers spawning workers (more than one level deep).
- Guarding against a hostile orchestrator. The guard stops drift, not
  deliberate workarounds (see [Guard](#guard)).
- Importing tasks from GitHub issues or in-repo ticket files (possible
  later; the ledger is the source of truth).
- Automatic scheduling of ready tasks by herdmux. The orchestrator LLM
  decides what to dispatch and when.

## Terms

| Term | Meaning |
| --- | --- |
| Orchestrator | A Claude Code pane launched by `herdmux orchestrate`, marked `@pane_orchestrator=<orch-id>`. |
| Worker | An agent pane spawned through `task dispatch`, with `@pane_spawned_by` set to its orchestrator. |
| Goal | A unit of user intent inside one orchestrator: tasks plus one integration branch. |
| Task | One brief, handed to one worker at a time. |
| Integration branch | The branch a goal's work lands on, through fast-forward merges. It becomes the PR. |
| Brief | The fixed-format task description a worker starts from. |
| Handoff | The fixed-format final report a worker ends with. |
| Inbox | Results queued for an orchestrator until they can be delivered. |
| Ledger | One JSON file per orchestrator holding its goals, tasks, and their states. |

## Launch

`herdmux orchestrate [--cwd DIR] [--window] [--desc TAG] [--merge-mode supervised|auto] [--worker-mode MODE] [--worker-agent claude|codex|opencode]`

It starts a **fresh** Claude Code session. It never converts a running one,
so the guard can be scoped to the orchestrator's own settings and costs
every other agent nothing.

Launch command:

```
claude --settings <generated orchestrator settings.json> \
       --disallowedTools Edit,Write,NotebookEdit,Agent \
       --append-system-prompt <orchestrator rules>
```

- The generated settings register the `PreToolUse` guard
  (`herdmux hook guard`) and the orchestrator's `Stop` / `UserPromptSubmit`
  inbox hooks. Global hook registration in `src/adapter/claude/` is not
  changed.
- `Agent` is disallowed except for the read-only `Explore` type. How to
  express "Agent, but only Explore" (a guard rule on `subagent_type`, or a
  settings permission) is decided at implementation. Every change happens
  in a pane the sidebar can see.
- herdmux generates an `orch-id`, sets `@pane_orchestrator=<orch-id>`, and
  creates the ledger. It records the Claude session id once `SessionStart`
  reports it, so a resumed session can reattach to its ledger.
- Orchestrator rules ship with herdmux as a skill (`skills/orchestrator/`)
  plus the appended system prompt.

A lead kept all day (use case 3) is just an orchestrator that is not closed.

## Guard

`herdmux hook guard` runs as the orchestrator's `PreToolUse` hook. It
allows a call or returns `permissionDecision: "deny"` with a reason that
points back to delegation, e.g. "Orchestrators don't edit code. Brief a
worker with `herdmux task add` and `task dispatch`." Deny rules hold in
every permission mode, including bypass.

**Purpose: stop drift, not sandbox.** The guard stops a well-meaning
orchestrator from editing "just this once". It does not try to stop
deliberate workarounds. For example, a `verify` recipe could write files in
a worker's worktree, and the orchestrator can get any code written by
briefing a worker, which is the point. The allowlist should be strict
enough to stop drift and no stricter.

Allowed:

- Read, Grep, Glob, and other read-only tools.
- `Agent` with `subagent_type: Explore`.
- Bash, where every command in the line (split on `&&`, `||`, `;`, `|`)
  matches the allowlist and there is no output redirection other than to
  `/dev/null`:
  - `herdmux …` except `task approve` and `pause --clear`.
  - Read-only git: `status`, `diff`, `log`, `show`, `branch` (listing),
    `rev-parse`, `merge-base`, `ls-files`, `worktree list`.
  - `git merge --ff-only <worker branch>` while on an integration branch
    from the ledger.
  - `git push` of an integration branch from the ledger.
  - `gh pr create`, `gh pr view`, `gh pr list`, `gh issue view`.
  - Plain read utilities: `ls`, `cat`, `head`, `tail`, `wc`, `rg`, `grep`,
    `find` (without `-exec` or `-delete`).

Denied (examples, not a complete list):

- Edit, Write, NotebookEdit, and `Agent` with any other subagent type.
- Builds and tests (`cargo test`, `npm test`, `make`, …). Verification
  belongs to herdmux's [verify rerun](#verification-and-review) and to
  reviewer workers, and running tests pulls the orchestrator into
  debugging.
- Any other git write: `commit`, `checkout`/`switch` away from the
  integration branch, non-ff merges, `rebase`, `reset`, `push` of other
  branches.
- Raw `tmux kill-pane`. Use `herdmux agent close`.

The guard reads the allowlist from a built-in default, extendable per repo
(config location decided at implementation).

## Workers

- **Depth 1.** `agent spawn` and `task dispatch` exit 6 when the caller's
  pane is itself a worker (its `@pane_spawned_by` is an orchestrator).
  Workers may still use their agent's in-process subagents.
- **Cap.** At most 4 concurrent workers per orchestrator by default
  (configurable), shared across all its goals. `task dispatch` past the cap
  exits 6 with a "cap reached" message. The orchestrator waits for a slot.
- **Placement.** One tmux window per worker, in the orchestrator's session,
  named after its tag. A split of the orchestrator's window would be too
  small to use when the user jumps in.
- **Permission mode.** `auto` by default. `--worker-mode` on `orchestrate`
  overrides it for that orchestrator. Changes are confined to the worker's
  worktree. The verify rerun, review, and supervised merges keep the user in
  control of the integration branch.
- **Rules file.** herdmux ships a default `worker.md`, and a repo can
  override or extend it with `.herdmux/worker.md`. Every brief starts with
  "Read <path to worker.md>". The default says:
  - Don't ask the human questions. Report `needs-input` in the handoff
    instead.
  - The brief's acceptance criteria are the whole bar.
  - Merge the integration branch's tip into your branch, and pass `verify`,
    before reporting done.
  - End with the handoff format, exactly.
- **Human access.** The user may prompt a worker directly. The orchestrator
  checks a worker's state (`agent list`) before prompting it and doesn't
  assume it is the only one driving it.

## Branches

- Each goal has an **integration branch**. The orchestrator picks its name
  from the project's conventions: CLAUDE.md, AGENTS.md, CONTRIBUTING, and
  the ~20 most recent branch names (this repo: `feat/`, `fix/`, `perf/`).
  It passes the name as `--branch`.
- herdmux only validates the name: a valid ref, free, and no clash with an
  existing ref (`feat/x` vs `feat/x/y`). When no convention can be found,
  it falls back to today's `@agent-sidebar-branch-prefix` plus slug.
- **Worker branches** are `<integration>-<task-slug>`, e.g.
  `feat/orchestrator-guard`, and inherit the type prefix. They never become
  PRs of their own.
- **Flow.** A worker branches from the integration branch. Before reporting
  done, it merges the integration tip into its own branch. The orchestrator
  then fast-forwards the integration branch to it (`merge --ff-only`). A
  merge that can't fast-forward goes back to a worker, because resolving
  conflicts is writing code.
- **Fan-out (use case 2).** The integration branch is the current branch.
- The orchestrator never merges into `main`. At the end of a goal it pushes
  the integration branch and opens a PR.

## Ledger

One JSON file per orchestrator:
`${XDG_STATE_HOME:-~/.local/state}/herdmux/orchestrators/<orch-id>/ledger.json`
(same state dir as `src/resume/store.rs` and `src/park.rs`). Handoffs and
verify logs are stored next to it:
`handoffs/<task-id>-<attempt>.md`, `verify/<task-id>-<attempt>.log`.

Sketch (field names settled at implementation):

```json
{
  "orch_id": "o-7f3a",
  "session_id": "<claude session id>",
  "repo": "/path/to/repo",
  "merge_mode": "supervised",
  "worker_cap": 4,
  "goals": [{
    "id": "g1",
    "title": "Orchestrator mode v1",
    "integration_branch": "feat/orchestrator",
    "state": "active",
    "tasks": [{
      "id": "t3",
      "slug": "guard",
      "brief": { "goal": "…", "scope": "…", "out_of_scope": "…",
                 "acceptance": ["…"], "verify": "cargo test guard",
                 "context": ["docs/superpowers/specs/…"] },
      "blocked_by": ["t1"],
      "state": "running",
      "attempts": [{ "n": 1, "pane": "%14", "branch": "feat/orchestrator-guard",
                     "started_at": 0, "handoff": null, "verify": null }]
    }]
  }]
}
```

Task states: `todo → running → handed-off → verified → merge-ready →
merged`, plus `failed` and `needs-input`. `merge-ready` only exists in
supervised mode.

Writes go through one module with file locking. Hooks from several worker
panes can finish at the same moment.

## Brief and handoff formats

**Brief** (checked by `task add` / `task dispatch`; missing fields are a
usage error):

- Goal: the task's scoped goal. The overall goal is included "as context
  only".
- Scope, and out of scope.
- Acceptance: a list of testable criteria.
- Verify: one shell command, run in the worker's worktree.
- Context: pointers (spec, ticket, notes, commits), not pasted content.

**Handoff** (the worker's final message, extracted by herdmux from the
reply that `agent read` returns):

```
## Handoff
Status: done | partial | blocked | needs-input
Branch: <branch>
Done: <what changed, short>
Verification: unit-test-verified | type-check-only | live-verified | not-verified — <detail>
Questions: <only for needs-input>
Follow-ups: <anything out of scope noticed>
```

If no handoff block can be parsed, the attempt is treated as `partial` with
a note.

## Commands

New or extended CLI surface (v1 unless marked):

| Command | Purpose |
| --- | --- |
| `herdmux orchestrate …` | Launch an orchestrator ([Launch](#launch)). |
| `herdmux task goal add --title T [--branch B]` | Create a goal and its integration branch (validated as in [Branches](#branches)). |
| `herdmux task add --goal G <brief: flags or stdin JSON/markdown>` | Add a task. Validates the brief. |
| `herdmux task list [--goal G] [--json]` / `task show <id>` | Read the ledger. |
| `herdmux task dispatch <id> [--agent A]` | Check the cap, depth, pause, and `blocked_by`, then claim the task, create the worker branch and worktree, spawn the worker with its brief, and record the attempt. All in one step. |
| `herdmux task retry <id>` | A fresh worker with the original brief plus the last handoff and branch. |
| `herdmux task approve <id \| --goal G>` | Approve merge-ready tasks. Refused from orchestrator panes. |
| `herdmux agent close <target>` | Close a worker pane and remove its worktree. Refused unless the caller is the worker's `spawned_by`. |
| `herdmux pause [--clear] [--reason R]` | Global spawn pause (tmux server option). `--clear` is refused from orchestrator panes. |
| `herdmux inbox [--peek]` | Print and drain pending results (a fallback for when hook delivery didn't happen). |
| `herdmux agent wait --any <targets…> \| --children` | **v2.** Return when the first of several stops. |
| `herdmux agent list --children` | Only the caller's workers. |
| `herdmux hook guard` | The PreToolUse guard (internal). |

## Verification and review

- **Verify rerun.** When a worker hands off with `done`, herdmux runs the
  task's `verify` command in the worker's worktree, as a detached process
  started from the worker's Stop hook. Output goes to
  `verify/<task>-<attempt>.log`. Pass → `verified`; fail → `failed`, with
  the tail of the log in the inbox item. The orchestrator may only merge
  verified tasks. The point: trust the artifacts, not what the worker says
  it did.
- **Per-goal review.** When all of a goal's tasks are merged, the
  orchestrator dispatches a fresh reviewer worker that reads the
  integration branch cold, checking two things: the project's standards,
  and the goal's spec. Findings become fix-up tasks. Fix-ups are capped at
  2 rounds per goal; after that, the goal goes to the user.

## Failure and retry

A task attempt fails when its worker ends in `error`, its pane disappears,
it reports `blocked` or `partial`, or the verify rerun fails. The ledger
marks it `failed` with the reason, and an inbox item tells the orchestrator.

The orchestrator may `task retry` up to 2 times. Each retry is a fresh
worker given the original brief, the last handoff, and its branch. After
that, the task goes to the user. A worker shown as `blocked` on a
permission dialog is not a failure. It waits for the user, as it does
today, through the sidebar and a desktop notification.

## Inbox and delivery

Results (handoffs, verify outcomes, failures, approvals) are added to the
orchestrator's inbox. Delivery, in order of preference:

1. **Stop hook (v1).** When the orchestrator is about to stop and the inbox
   is not empty, its Stop hook returns `decision: "block"` with the items as
   the reason, so Claude keeps going with them. Nothing is typed. The
   `stop_hook_active` flag in the payload guards against loops.
2. **UserPromptSubmit (v2).** Items that arrive while the user is typing to
   the orchestrator are attached to their next prompt as
   `additionalContext`.
3. **Idle wake (v2).** When the orchestrator is idle and an item arrives,
   herdmux types `[herdmux] N results ready` into its pane, but only if a
   screen capture shows an empty input box. Otherwise it waits for path 1
   or 2.

`herdmux inbox` remains as a manual fallback.

**Worker questions.** When a handoff says `needs-input`, the orchestrator
answers from the spec or notes when they cover it (`agent prompt` the
worker, or `task retry` with the answer added to the brief). Otherwise it
collects the open questions and brings them to the user in one batch: ask
once, late, with everything needed to decide. Permission dialogs always go
to the user and are never answered by the orchestrator.

## Trust and control

- **Merge mode** per orchestrator:
  - `supervised` (default): a verified task becomes `merge-ready` and
    waits for user approval.
  - `auto`: the orchestrator may merge verified tasks.

  Push and PR creation are allowed in both modes, never a merge into
  `main`.
- **Approval** happens outside the orchestrator so it can't be worked
  around: `herdmux task approve` from a normal shell (v1), or a sidebar key
  on a "merge ready" row (v2). The orchestrator explains in chat what is
  waiting and why. An approval is delivered to its inbox.
- **Pause.** A global tmux option that `task dispatch` and `agent spawn`
  check. While it is set, no new workers start anywhere, and running ones
  continue. It's set or cleared with `herdmux pause` (v1) or a sidebar key
  with a visible banner (v2).
- **Cleanup.** After a merge, the orchestrator calls `agent close` on the
  worker: the pane closes and the worktree and branch are removed.
  Worktrees of unmerged or failed attempts stay for inspection. This
  reverses the current `tmux-agents` rule of leaving spawned agents running
  in orchestrator mode only.

## Sidebar (v2)

- Workers nested under their orchestrator.
- The orchestrator row shows goal progress (`3/5 · 1 blocked`), the inbox
  count, and a merge-ready marker.
- Keys: approve on a merge-ready row, toggle pause (with a banner).
- Every rendered change is covered by inline `insta` snapshots, per
  CLAUDE.md.

## Scope

**v1**: the smallest set that runs a full supervised goal:

- `herdmux orchestrate`, the guard, and the orchestrator skill and rules.
- The ledger and the `task` commands (`goal add`, `add`, `list`, `show`,
  `dispatch`, `retry`, `approve`). `task dispatch` enforces the cap, depth,
  and pause.
- `worker.md` default and repo override.
- Handoff extraction, the verify rerun, failure marking.
- `agent close`, `agent list --children`, `herdmux pause`.
- Inbox delivery through the Stop hook only, plus `herdmux inbox`.

**v2**:

- Sidebar tree, approve and pause keys, banner.
- UserPromptSubmit and idle-wake delivery.
- `agent wait --any / --children`, which also helps Codex-driven scripts.
- Optional: import tasks from GitHub issues.

## Risks & open questions

- **Claude Code hook contracts.** Before building, verify against current
  Claude Code docs:
  - the PreToolUse `permissionDecision` deny output
  - Stop `decision: block` and `stop_hook_active`
  - UserPromptSubmit `additionalContext`
  - `--settings` merging with the user's own settings, and whether
    user-level hooks still fire

  The `hook.sh` wrapper `exec`s the binary, so stdout already reaches the
  agent (the Codex `PermissionRequest` handler relies on this).
- **Status after a blocked Stop.** When the Stop hook blocks to deliver the
  inbox, herdmux's own Stop handling must not flip the pane to idle and
  fire a "task completed" notification.
- **Parsing Bash in the guard.** Splitting compound commands is
  best-effort. Subshells, `$(…)`, heredocs, and `eval` are denied outright
  rather than parsed. That's acceptable under "drift, not sandbox".
- **`Explore`-only Agent.** If Claude Code can't restrict `Agent` by
  subagent type in settings, the guard checks `tool_input.subagent_type`.
- **Concurrent ledger writes** from several worker hooks: file locking, and
  atomic write-then-rename.
- **Long verify commands.** They run detached and must not block the hook.
  They need a timeout and must survive the worker pane closing.
- **Codex workers.** Handoff extraction depends on `agent read` returning
  Codex's last reply, which works today, and on Codex following
  `worker.md`.
- **Worktree disk use.** Up to 4 worktrees per orchestrator, plus failed
  ones kept for inspection. Consider a `task prune` later.

## Prior art

- Matt Pocock's skills (v1.3.2 plus unreleased `main`, github.com/mattpocock/skills):
  - `implement-spec`: task graph, fresh worker per ticket in its own
    worktree, merger step, two-part review.
  - `chief-of-staff`: delegate and remember.
  - `software-factory`: "a run's only memory is the ticket tracker, the git
    host and the orchestrator".
  - `loop-me`: "push right".
  - Recursion limits belong to the harness.
- poteto (Lauren):
  - The `orchestrate` and `pstack` skills (github.com/cursor/plugins): the
    planner does no coding; a structured brief with a `verify` recipe; a
    fixed handoff with a verification level; separate verifiers; a
    script-owned state file; an Andon pause; a shared `worker.md`.
  - `noodle` (github.com/poteto/noodle): a PreToolUse hook that enforces
    worktrees, trust modes, and merges done one at a time.

## Success criteria

- An orchestrator launched with `herdmux orchestrate` can't edit files,
  build, test, or commit. Each attempt is denied with a reason that points
  to delegation.
- A supervised goal with 3 tasks, one of them blocked by another, runs from
  start to finish:
  - dispatch stays under the cap
  - workers report in the handoff format
  - herdmux reruns verify
  - the user approves with `herdmux task approve`
  - fast-forward merges land on a branch named after the project's
    convention
  - the per-goal review runs
  - a PR is opened

  The orchestrator never has to poll.
- Killing a worker pane mid-task marks the attempt failed and the
  orchestrator is told through its inbox. `task retry` starts a fresh
  worker with the previous handoff.
- Restarting the orchestrator session (resume) reattaches to the same
  ledger and continues.
- A worker that tries to spawn a worker, a 5th worker past the cap, and a
  dispatch during a pause are each refused with exit 6.
