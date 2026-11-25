# Claude Code hook contracts: PreToolUse deny, Stop block, waking an idle session

Research for issue #11, "What do Claude Code's PreToolUse and Stop hooks guarantee?".

- **Checked on:** 2026-11-25
- **Claude Code version:** `claude --version` prints `2.1.332 (Claude Code)`. This is also the newest entry in the official changelog (dated November 25, 2026), so the docs and the installed CLI describe the same release.
- **Method:** official documentation, the official changelog, and `claude --help` output only. No `claude` session was started to test behavior. Everything the docs do not settle is marked unverified and listed under [Needs a live test](#needs-a-live-test).
- **Docs location:** the current official site is `https://code.claude.com/docs/`. The older `docs.anthropic.com/en/docs/claude-code/hooks` and `docs.claude.com/en/docs/claude-code/hooks` URLs both answer `301` to `https://code.claude.com/docs/en/hooks`. Every page below was read as its Markdown rendering (the same URL with `.md` appended).

Status words used below:

- **Verified**: a primary source states it directly.
- **Verified (combined)**: follows from two or more documented statements, but no single sentence says it. Worth one cheap live test.
- **Unverified**: the docs are silent or ambiguous. Do not build on it before the live test.

Sources, abbreviated in the text:

| Short name | URL |
| :- | :- |
| Hooks reference | https://code.claude.com/docs/en/hooks |
| Hooks guide | https://code.claude.com/docs/en/hooks-guide |
| Permissions | https://code.claude.com/docs/en/permissions |
| Settings | https://code.claude.com/docs/en/settings |
| Settings reference | https://code.claude.com/docs/en/settings-reference |
| CLI reference | https://code.claude.com/docs/en/cli-reference |
| Env vars | https://code.claude.com/docs/en/env-vars |
| Tools reference | https://code.claude.com/docs/en/tools-reference |
| Interactive mode | https://code.claude.com/docs/en/interactive-mode |
| Headless | https://code.claude.com/docs/en/headless |
| Goal | https://code.claude.com/docs/en/goal |
| Sub-agents | https://code.claude.com/docs/en/sub-agents |
| Cross-session messaging | https://code.claude.com/docs/en/cross-session-messaging |
| Channels | https://code.claude.com/docs/en/channels |
| Channels reference | https://code.claude.com/docs/en/channels-reference |
| Agent view | https://code.claude.com/docs/en/agent-view |
| Scheduled tasks | https://code.claude.com/docs/en/scheduled-tasks |
| Plugin components | https://code.claude.com/docs/en/plugins/components |
| Changelog | https://code.claude.com/docs/en/changelog |

## Summary

| # | Question | Short answer | Status |
| :- | :- | :- | :- |
| 1 | PreToolUse deny output | `hookSpecificOutput.permissionDecision: "deny"` plus `permissionDecisionReason`, exit 0, JSON alone on stdout | Verified |
| 1 | Holds in every permission mode | Yes, including `bypassPermissions` and `--dangerously-skip-permissions`. The hook fails open on crash or timeout unless `onFailure: "block"` is set | Verified |
| 1 | `tool_input` for Bash and Agent | Bash: `command`, `description`, `timeout`, `run_in_background`. Agent: `prompt`, `description`, `subagent_type`, `model`. `subagent_type` can be omitted by the model | Verified, presence of `subagent_type` on every call unverified |
| 2 | Stop block output | `{"decision": "block", "reason": "..."}`, exit 0. The reason is what Claude gets | Verified |
| 2 | `stop_hook_active` | `true` when the session is already continuing because of a stop hook | Verified |
| 2 | Limit on consecutive blocks | 8 in a row, reset by any tool call, configurable with `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` | Verified |
| 3 | Do plugin, user and `--settings` hooks all run | Yes, hooks merge across sources | Verified (combined) for `--settings` |
| 3 | Order | In parallel, all run to completion | Verified |
| 3 | Can one hook see another blocked | Not in the same firing. Only `stop_hook_active` on the next Stop | Verified (combined) |
| 4 | Timeout default and maximum | 600 s default for command hooks, per-hook `timeout` in seconds, no maximum documented | Verified, maximum unverified |
| 4 | On timeout | Hook is cancelled and its output discarded, so the stop goes through | Verified (combined) for Stop |
| 4 | Can a Stop hook wait for minutes | Yes, up to its timeout. The turn stays open while it waits | Verified, UI behavior unverified |
| 5 | Background Bash task that exits wakes the session | Yes, including after the turn has ended, as long as the process is alive | Verified in docs, interactive case worth a live test |
| 5 | Outside process can trigger a turn | Documented routes exist (`asyncRewake` hook, cross-session messaging, channels), each with limits. No CLI command posts a prompt into a running interactive session | Mixed, see section 5 |

## 1. PreToolUse deny

### 1a. Exact output to deny with a reason the model sees

**Answer (verified).** Exit 0 and print exactly one JSON object to stdout:

```json
{
  "hookSpecificOutput": {
    "hookEventName": "PreToolUse",
    "permissionDecision": "deny",
    "permissionDecisionReason": "Destructive command blocked by hook"
  }
}
```

- Source, Hooks reference, [How a hook resolves](https://code.claude.com/docs/en/hooks#how-a-hook-resolves): "Claude Code reads the JSON decision, blocks the tool call, and shows Claude the reason."
- Source, Hooks reference, [PreToolUse decision control](https://code.claude.com/docs/en/hooks#pretooluse-decision-control): `permissionDecision`: "`"deny"` prevents the tool call." `permissionDecisionReason`: "For `"deny"`, shown to Claude."
- `hookEventName` is required inside `hookSpecificOutput`: "It requires a `hookEventName` field set to the event name." ([JSON output](https://code.claude.com/docs/en/hooks#json-output))
- stdout must hold nothing else: "Print nothing but the JSON object to stdout." A shell profile that echoes a line first turns the output into plain text and the decision is silently ignored ([Hooks guide, Hook JSON has no effect](https://code.claude.com/docs/en/hooks-guide#hook-json-has-no-effect)).
- `permissionDecision` at the top level instead of inside `hookSpecificOutput` is ignored without an error (same guide section, "Fields at the wrong level").

**Equivalent exit-code form (verified).** Exit 2 with the reason on stderr. "A hook that blocks by exiting 2 routes the same way as `"deny"`: Claude sees the stderr message as the denial reason." The model receives it with a prefix, for example `PreToolUse:Bash hook error: [<hook command>]: Blocked: rm commands are not allowed` ([Exit code 2](https://code.claude.com/docs/en/hooks#exit-code-2)). The JSON form gives the cleaner reason text.

**Do not use (verified).**

- Top-level `decision` / `reason` are deprecated for PreToolUse: "The deprecated values `"approve"` and `"block"` map to `"allow"` and `"deny"` respectively."
- `continue: false` does not block the call: "It doesn't block a `PreToolUse` tool call, so to do that, also return `permissionDecision: "deny"`".
- Exit 1 is not a block: "Exit code 1 without valid JSON output is a non-blocking error unless the hook is one whose failure blocks the action".

**Fail-open by default (verified).** A hook that cannot start, crashes, exits with a code other than 0 or 2, prints invalid JSON, or times out lets the tool call proceed: "On `PreToolUse`, a timed-out `command`, `http`, or `mcp_tool` hook doesn't block the tool call ... so don't count on a stalled hook to act as a gate." To fail closed, set `"onFailure": "block"` on the handler ("Requires Claude Code v2.1.295 or later"). Source: Hooks reference, [Timeouts](https://code.claude.com/docs/en/hooks#timeouts) and [Block the action when a hook fails](https://code.claude.com/docs/en/hooks#block-the-action-when-a-hook-fails). Changelog 2.1.295 (October 8, 2026): "Added `onFailure: "block"` for command and HTTP hooks".

### 1b. Does a hook deny hold in every permission mode, including bypass?

**Answer (verified): yes.**

- Hooks guide, [Hooks and permission modes](https://code.claude.com/docs/en/hooks-guide#hooks-and-permission-modes): "a hook that returns `permissionDecision: "deny"` blocks the tool even in `bypassPermissions` mode or with `--dangerously-skip-permissions`. `PreToolUse` hooks fire before any permission-mode check, in every permission mode, including `dontAsk`."
- Permissions, [Precedence among rules, hooks, and mods](https://code.claude.com/docs/en/permissions#precedence-among-rules-hooks-and-mods): "A blocking hook also takes precedence over allow rules."
- Changelog 2.0.30 (October 30, 2025): "Fixed hooks and plugins not executing when using --dangerously-skip-permissions flag".
- With several PreToolUse hooks, the strictest wins: "precedence is `deny` > `defer` > `ask` > `allow`."

**Documented exceptions and gaps (all verified).** The deny holds when the hook runs and nothing with higher authority overrides it. The docs name these cases:

1. **Mods can override a hook deny on unmanaged machines.** "Your setup might lack managed settings, a `managed-mcp.json` file, and a Team or Enterprise `/login` as the session's credential. In that setup, the mod can approve a call that a `PreToolUse` hook blocked". (Permissions, same section.) This only applies if the user has installed a mod that handles `tool.check`.
2. **Hooks can be switched off as a whole.** `--bare` (`claude --help`: "Minimal mode: skip hooks"; Headless: "Hooks still don't run in bare mode when you pass them with `--settings`"), `--safe-mode` (`claude --help` lists hooks among the customizations it disables; whether that includes `--settings` hooks is not stated), `disableAllHooks`, and the managed setting `allowManagedHooksOnly` ("Your user, project, local, and plugin hooks are blocked").
3. **Workspace trust.** In an interactive session "Claude Code holds back hooks from every settings file ... until you accept the workspace trust dialog for the folder" (Hooks reference, [Workspace trust](https://code.claude.com/docs/en/hooks#workspace-trust)). Whether this also holds back hooks passed with `--settings` is unverified.
4. **Paths where PreToolUse never fires.** Shell commands a skill injects while it loads (use `PreSkillShellCommand`), files referenced with `@` in a prompt, and `EndConversation` calls ([PreToolUse](https://code.claude.com/docs/en/hooks#pretooluse)).
5. **Tools that run commands under another name.** A `Bash` matcher also covers Monitor commands only from v2.1.314 ([Match Monitor commands](https://code.claude.com/docs/en/hooks#match-monitor-commands)). On Windows the PowerShell tool needs `Bash|PowerShell`. Edits can also arrive through `NotebookEdit` and MCP tools, which a matcher of `Edit|Write` does not cover.
6. **The `if` filter is best-effort.** "Because the `if` filter is best-effort, use the permission system rather than a hook to enforce a hard allow or deny." ([How `if` patterns match Bash commands](https://code.claude.com/docs/en/hooks#how-if-patterns-match-bash-commands))

Related, verified: settings-file and plugin hooks also run inside subagents. "When a subagent calls a tool, tool events such as `PreToolUse` and `PostToolUse` fire the same configured hooks as in the main conversation, and the input carries the `agent_id` and `agent_type` common input fields" ([Hook locations](https://code.claude.com/docs/en/hooks#hook-locations)). So a deny hook also binds subagents the session spawns in-process, and the hook can tell main-thread calls from subagent calls.

### 1c. Which `tool_input` fields does the hook receive for `Bash` and `Agent`?

**Answer (verified).** Every PreToolUse hook receives the common fields (`session_id`, `prompt_id`, `transcript_path`, `cwd`, `scratchpad_dir`, `permission_mode`, `effort`, `hook_event_name`, and `agent_id` / `agent_type` when inside a subagent or `--agent` session) plus `tool_name`, `tool_input`, `tool_use_id`. Source: Hooks reference, [Common input fields](https://code.claude.com/docs/en/hooks#common-input-fields) and [PreToolUse input](https://code.claude.com/docs/en/hooks#pretooluse-input).

`tool_input` for **Bash**:

| Field | Type | Notes from the docs |
| :- | :- | :- |
| `command` | string | The shell command to execute |
| `description` | string | Optional |
| `timeout` | number | Optional, milliseconds |
| `run_in_background` | boolean | Whether to run the command in background |

`tool_input` for **Agent**:

| Field | Type | Notes from the docs |
| :- | :- | :- |
| `prompt` | string | The task for the agent to perform |
| `description` | string | Short description of the task |
| `subagent_type` | string | "Type of specialized agent to use", example `"Explore"` |
| `model` | string | Optional model alias |

**Is `subagent_type` there? Documented yes, guaranteed no.**

- It is a documented field of the Agent tool input (table above).
- The model may omit it (verified): "An Agent tool call that omits `subagent_type` fails with `subagent_type is required` when the session has no `general-purpose` subagent to fall back on." (Sub-agents.) So in a normal session an Agent call without `subagent_type` is valid and runs `general-purpose`.
- **Unverified:** whether the hook sees the field filled in with the default when the model omitted it, and what a fork call looks like (the changelog names `subagent_type: "fork"`, 2.1.232). A hook must treat a missing `subagent_type` as possible.
- **Unverified:** whether the table is exhaustive. Other docs imply more Agent parameters: Env vars says `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` removes "the `run_in_background` parameter from the Bash, PowerShell, and subagent tools", and Tools reference says "a call that carries a `name` can launch a teammate". The hooks reference does not list these for Agent.
- The tool was renamed: "In version 2.1.63, the Task tool was renamed to Agent. Existing `Task(...)` references in settings and agent definitions still work as aliases." (Sub-agents.) Whether a hook *matcher* of `Task` still matches is not stated. Match on `Agent`.

## 2. Stop block

### 2a. Exact output

**Answer (verified).** Exit 0 and print:

```json
{
  "decision": "block",
  "reason": "Must be provided when Claude is blocked from stopping"
}
```

- Source, Hooks reference, [Stop decision control](https://code.claude.com/docs/en/hooks#stop-decision-control): `decision`: "`"block"` prevents Claude from stopping. Omit to allow Claude to stop". `reason`: "Required when `decision` is `"block"`. Tells Claude why it should continue".
- Exit-code form: "A hook that blocks by exiting 2 routes the same way as `reason`: Claude receives the stderr message as the explanation for why it should continue."
- `continue: false` wins over a block: "on events such as `Stop` and `SubagentStop`, the field takes precedence over exit code 2, so Claude or the subagent ends its turn." ([Exit code 2](https://code.claude.com/docs/en/hooks#exit-code-2))
- One special case: on `Stop`, "when your hook exits 2 with nothing on stdout and its stderr says a file is missing, such as `No such file or directory`, Claude Code treats the run as a non-blocking error." A handover text that happens to contain that phrase on stderr would not block. Use the JSON form.

**A second, non-error way to continue (verified, v2.1.163+).** Return `hookSpecificOutput.additionalContext` instead of `decision`:

```json
{
  "hookSpecificOutput": {
    "hookEventName": "Stop",
    "additionalContext": "Please run the test suite before finishing"
  }
}
```

"Non-error feedback for Claude. The conversation continues so Claude can act on it, but unlike `decision: "block"` it is shown in the transcript as hook feedback rather than a hook error". The docs recommend it "when the hook is working as designed and giving Claude guidance". It goes "through the same loop protections as `decision: "block"`, namely the `stop_hook_active` input and the 8-consecutive-continuation cap". Changelog 2.1.163 (June 4, 2026): "Stop and SubagentStop hooks can now return `hookSpecificOutput.additionalContext` to give Claude feedback and keep the turn going without being labeled a hook error".

### 2b. What the model sees

- **Verified:** with `decision: "block"` the model gets the `reason` text; with exit 2 it gets stderr. The user sees it presented as a hook error.
- **Verified:** with `additionalContext` the text is wrapped in a system reminder and inserted "at the end of the turn. The conversation continues so Claude can act on the feedback." The transcript labels it `Stop hook feedback`. ([Add context for Claude](https://code.claude.com/docs/en/hooks#add-context-for-claude))
- **Verified size limit for `additionalContext`:** 10,000 characters. Over that, "Claude Code saves the output to a file in the session directory. It replaces the output with the file path and a preview of up to the first 2,000 characters", and "Claude Code doesn't ask Claude to read the file". No setting raises the cap. ([JSON output](https://code.claude.com/docs/en/hooks#json-output))
- **Unverified:** whether `reason` has a size cap. The cap list names `additionalContext`, `systemMessage`, `initialUserMessage` and plain stdout, not `reason`.
- **Unverified:** the exact wrapper text the model sees around `reason`.
- **Verified caution on wording:** "Text framed as out-of-band system commands can trigger Claude's prompt-injection defenses, which causes Claude to surface the text to you instead of treating it as context." The docs say to write `additionalContext` "as factual statements rather than imperative system instructions".

### 2c. `stop_hook_active`

**Answer (verified).** "The `stop_hook_active` field is `true` when Claude Code is already continuing as a result of a stop hook. Check this value or process the transcript to avoid blocking on a condition that will never resolve." ([Stop input](https://code.claude.com/docs/en/hooks#stop-input))

It says *a* stop hook, not *this* hook. Every Stop hook in the session sees the same flag, whichever hook caused the continuation (see section 3).

Other Stop input fields (verified): `last_assistant_message` (use it rather than reading the transcript, which "isn't guaranteed to include the final message at Stop time"), and since v2.1.145 `background_tasks` and `session_crons`, which "let hooks distinguish "session is done" from "session is paused waiting for background work to wake it back up"".

### 2d. Limit on consecutive blocks

**Answer (verified): 8.** "Claude Code applies an 8-consecutive-continuation cap: after stop hooks have continued the turn eight times in a row, Claude Code overrides the next block and ends the turn. The count of consecutive continuations resets each time Claude calls a tool. To raise the cap, set `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP`." ([Stop input](https://code.claude.com/docs/en/hooks#stop-input))

- Env vars: "Maximum number of consecutive times a Stop or SubagentStop hook may block the turn from ending before Claude Code overrides it and ends the turn anyway (default: 8). Set to `0` to disable the cap."
- When it trips, Claude Code "ends the turn with a warning that the Stop hook blocked too many consecutive times" ([Hooks guide](https://code.claude.com/docs/en/hooks-guide#stop-hook-hits-the-block-cap)).
- Introduced in 2.1.143 (May 15, 2026): "Fixed stop hooks that block repeatedly looping forever — the turn now ends with a warning after 8 consecutive blocks". Older versions have no cap, going by that entry.

### 2e. When Stop fires at all (verified)

- "Runs when the main Claude Code agent has finished responding. Does not run if the stoppage occurred due to a user interrupt. API errors fire StopFailure instead."
- "`Stop` hooks fire whenever Claude finishes responding, not only at task completion." (Hooks guide, Limitations.)
- `Stop` has no matcher support, and a handler with an `if` field does not run on Stop ("On other events, a hook with `if` set doesn't run").
- Subagents fire `SubagentStop`, not `Stop`.

## 3. Several hooks on one event

### 3a. Do the plugin hook, the user-settings hook and a `--settings` hook all run?

**Answer: yes. Verified for plugin plus settings files, verified (combined) for `--settings`.**

- Plugins are their own hook source: Hooks reference, [Hook locations](https://code.claude.com/docs/en/hooks#hook-locations) lists "Plugin `hooks/hooks.json`" with scope "When plugin is enabled", next to the settings files. "Claude Code registers them when a session loads the plugin, and they fire on their events from then on." (Plugin components.)
- Hooks merge instead of overriding: "Hook entries merge across settings levels rather than replacing each other" (Hooks reference) and "Hooks merge across files rather than replacing each other" (Settings reference, [`hooks`](https://code.claude.com/docs/en/settings-reference#hooks)).
- `--settings` is one level of that stack: "Settings precedence, highest first: managed settings, command line, project local, shared project, user." (Settings, [Settings precedence](https://code.claude.com/docs/en/settings#settings-precedence).) CLI reference on `--settings`: "Values you set here override the same keys in your `settings.json` files for this session, but most lists merge with theirs."
- Hooks given by `--settings` are a recognized source: changelog 2.1.327 (November 17, 2026), "Fixed `/hooks` leaving out hooks given by `--settings`".
- No sentence says "a `hooks` object passed with `--settings` merges with the hooks in your settings files" in those words, hence "combined".

Duplicates (verified): "If you define the same handler in more than one settings file, it runs once. A plugin's or skill's copy of the same handler stays separate." ([Hook handler fields](https://code.claude.com/docs/en/hooks#hook-handler-fields))

### 3b. In order or in parallel?

**Answer (verified): in parallel, and all of them run to completion.**

- "When an event fires, its matching hooks run in parallel." (Hooks reference, Hook handler fields.)
- "When multiple hooks match the same event, every hook's command runs to completion before Claude Code merges the results. One hook returning `deny` doesn't stop sibling hooks from executing. Don't rely on one hook's `deny` to suppress side effects in another hook." (Hooks guide, [Combine results from multiple hooks](https://code.claude.com/docs/en/hooks-guide#combine-results-from-multiple-hooks).)

No ordering between sources is documented, and none can be relied on.

### 3c. Can one hook see that another blocked?

**Answer: not during the same firing (verified, combined). Afterwards only through `stop_hook_active`.**

- Hooks for one event run in parallel and results are merged only after all have finished, so a hook has no input that carries a sibling's decision.
- On the *next* Stop event every Stop hook gets `stop_hook_active: true`, which says some stop hook continued the turn. It does not say which one.
- How the results merge is documented for PreToolUse (strictest decision wins) and for `additionalContext` ("When several hooks return `additionalContext` for the same event, Claude receives all of the values."). **Unverified** for Stop: when two Stop hooks both block, whether Claude receives both reasons or only one.

## 4. Hook time limits

**Default (verified).** Hooks reference, [Common fields](https://code.claude.com/docs/en/hooks#common-fields), `timeout`: "Seconds before canceling. ... Defaults: 600 for `command`, `http`, and `mcp_tool`; 30 for `prompt`; 60 for `agent`." Lower defaults apply to some events: 30 s on `UserPromptSubmit`, `PreModelSwitch`, `PostModelSwitch`; 10 s on `MessageDisplay`; `SessionEnd` hooks share a 1.5 s budget (raised to the longest per-hook `timeout`, at most 60 s). `PreToolUse` and `Stop` get the full 600 s default.

History: changelog 2.1.3 (January 9, 2026), "Changed tool hook execution timeout from 60 seconds to 10 minutes".

**Maximum (unverified).** The `timeout` field is per hook, in seconds. The docs state no upper bound for `command` hooks on `PreToolUse` or `Stop`. The only documented ceiling is the 60 s one for `SessionEnd`.

**What happens on timeout (verified).** Hooks reference, [Timeouts](https://code.claude.com/docs/en/hooks#timeouts): "Claude Code cancels a `command`, `http`, or `mcp_tool` hook that reaches its `timeout`, discarding the hook's output, so on most events a timed-out hook renders no decision."

- On `PreToolUse` the tool call proceeds unless `onFailure: "block"` is set (section 1a).
- On `Stop` there is no fail-closed option: under "The field has no effect on these hooks" the docs list "`Stop`, `SubagentStop`, `TaskCompleted`, and `TeammateIdle` hooks". A Stop hook that times out therefore renders no decision and the turn ends. The docs do not spell out the Stop case in one sentence, so this is verified (combined).
- The debug log records it as `timed out after <N>ms` ([Debug hooks](https://code.claude.com/docs/en/hooks#debug-hooks)).

**Can a Stop hook wait for minutes? (verified: yes, within its timeout.)** "By default, hooks block Claude's execution until they complete." A synchronous Stop hook may run for up to 10 minutes by default, longer with a larger `timeout`. While it runs the turn has not ended.

**Unverified:** what the interface does during a long Stop hook: whether `Esc` cancels the hook and ends the turn, whether the hook process is killed, and whether typed input is queued. The docs describe `Esc` during hooks only for `UserPromptSubmit`.

**Background variants (verified).** Two command-hook fields move a hook off the blocking path ([Command hook fields](https://code.claude.com/docs/en/hooks#command-hook-fields), [Run hooks in the background](https://code.claude.com/docs/en/hooks#run-hooks-in-the-background)):

- `async: true`: runs in the background, "can't block or control Claude's behavior", and "Claude Code doesn't enforce `timeout` on it". Its output is "delivered on the next conversation turn. If the session is idle, the response waits until the next user interaction."
- `asyncRewake: true`: "runs in the background and wakes Claude on exit code 2. The hook's stderr, or stdout if stderr is empty, is shown to Claude as a system reminder". "Claude Code still enforces `timeout` on a hook you run with `asyncRewake`." See section 5.

## 5. Waking an idle session

### 5a. Does a background Bash task that exits wake the session, also after the session has stopped?

**Answer (verified in the docs): yes, while the Claude Code process is alive. No, once the process has exited.**

- The task survives the end of the turn: "A command that the main conversation or a background subagent started keeps running after a final response, until it exits, is stopped, or reaches its time limit." (Tools reference, [When a background command stops](https://code.claude.com/docs/en/tools-reference#when-a-background-command-stops).)
- Its completion starts a turn: "When the background work finishes, Claude Code delivers the result to Claude as a new turn, so you don't have to prompt." (Goal, [Background work defers evaluation](https://code.claude.com/docs/en/goal#background-work-defers-evaluation).)
- The Stop hook docs describe exactly this state: `background_tasks` lets a hook tell ""session is done" from "session is paused waiting for background work to wake it back up"".
- Headless says the same for `-p` runs: "the run waits until the command exits or reaches its time limit. Claude then takes one more turn with the outcome." ([Background tasks at exit](https://code.claude.com/docs/en/headless#background-tasks-at-exit))
- Changelog: 2.1.140 (May 12, 2026) speaks of "background tasks that already notify on completion"; 2.1.332 fixed a VS Code case "when a background command, agent, workflow or monitor finished while Claude was idle".
- Process exit ends it: "Background tasks are automatically cleaned up when Claude Code exits." (Interactive mode, [Background Bash commands](https://code.claude.com/docs/en/interactive-mode#background-bash-commands).)

Caveats (verified):

- Only Claude can start one, by calling Bash with `run_in_background: true` (or when a foreground command hits its timeout and is moved). An outside process cannot attach a task to a session. A PreToolUse hook that denies "most Bash" must let the waiter command through.
- Time limit: "A local session you work in from a terminal, the desktop app, or the VS Code extension has no time limit on background commands." Unattended sessions (`-p`, SDK, CI, cloud) stop them after 30 minutes by default (10 in a `-p` run given a text prompt), 2 hours at most unless raised with `BASH_MAX_TIMEOUT_MS`.
- Memory pressure: Claude Code may stop background tasks "when the operating system reports critical memory pressure, provided the session has been idle for at least 30 minutes and no turn or subagent is running".
- `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` and `--bare` remove the feature.
- The woken turn is a normal turn: it ends with another `Stop` event.

The Interactive mode page itself does not spell out "an idle interactive session takes a new turn when a background command exits"; the statements above come from the Goal, Hooks, Headless and Tools pages. One live test is listed below.

### 5b. Supported ways for an outside process to make an idle session take a turn

No documented CLI command posts a prompt into a running interactive session. `claude --help` lists `agents`, `attach`, `logs`, `stop`, `respawn`, `rm` for background sessions; `attach` is an interactive terminal attach, and "`claude agents --json` is the supported way to read session state from outside Claude Code" (Agent view), which is read-only. What the docs do offer:

| Mechanism | What the docs guarantee | Limits | Status |
| :- | :- | :- | :- |
| `asyncRewake` command hook | "an `asyncRewake` hook that exits with code 2 wakes Claude immediately even when the session is idle." Its stderr (or stdout) reaches Claude as a system reminder | The hook process is started by a hook event, so it must already be waiting. Its `timeout` is enforced (600 s default). "Each execution creates a separate background process." Which events accept it is not stated | Verified that it exists; behavior on `Stop` unverified |
| Background Bash task | Section 5a | Must be started by Claude in a turn | Verified in docs |
| Cross-session messaging (v2.1.224+) | "When the receiving session is idle, Claude Code starts a new turn with the message." Another Claude session sends with the `SendMessage` tool. `notify_when_idle` gives one notice when a watched session "next goes idle or exits" | Sender is a Claude session, not an arbitrary process. A receiving session that bypasses permission prompts **holds** each message for approval unless the sender also bypasses, or `crossSessionInbound` is `accept`. Rate limits and a 50-message queue apply | Verified |
| Inbox socket of a session | Each session binds a Unix socket; the path is in `/status` ("Peer address") and in `CLAUDE_CODE_MESSAGING_SOCKET` for hooks and Bash commands. The docs name the use case "when you want a script or hook to post into a session" and describe a session's own child process "posting back to its own session's socket" | The message wire format is not documented, only the optional first line `{"type":"auth","token":"<token>"}`. Messages pass the same inbound controls. A connection that sends no complete line within 30 seconds is closed | Mechanism verified, use by an unrelated outside process unverified |
| Channels | "A channel is an MCP server that pushes events into your running Claude Code session". Events are queued and "processed in order" | Research preview. A custom channel is not on the allowlist and needs `--dangerously-load-development-channels`, which asks for confirmation in an interactive session and is ignored under `-p`. Needs claude.ai or Console API key auth. "the `--channels` flag syntax and protocol contract may change" | Verified, but preview |
| Session-scoped scheduled tasks | `/loop`, `CronCreate`, `ScheduleWakeup` re-run a prompt on a timer inside the session | Polling, not push. Started from inside the session | Verified |
| Monitor tool | Runs a script in the background and "feeds each output line back to Claude" | "Every watch Claude starts has a deadline: 5 minutes by default, at most 30 minutes". Started by Claude | Verified |
| Background subagent | A background subagent "reporting back to the session that started it" is listed among the events that fire `UserPromptSubmit`, so it starts a turn | Started by Claude; in-process | Verified |
| `--input-format stream-json` / Agent SDK streaming input | The process that owns stdin can send further user messages | Only for a `-p` or SDK session the caller launched itself, not a TUI in a tmux pane | Verified, different session type |
| Remote Control | Drive a local session from claude.ai or the mobile app | A person, not a local process API | Verified, not applicable |

Sources: Hooks reference ([Command hook fields](https://code.claude.com/docs/en/hooks#command-hook-fields), [Limitations](https://code.claude.com/docs/en/hooks#limitations), [UserPromptSubmit](https://code.claude.com/docs/en/hooks#userpromptsubmit)); Cross-session messaging ([Message delivery](https://code.claude.com/docs/en/cross-session-messaging#message-delivery), [Control inbound messages](https://code.claude.com/docs/en/cross-session-messaging#control-inbound-messages), [The session's inbox socket](https://code.claude.com/docs/en/cross-session-messaging#the-sessions-inbox-socket)); Channels and Channels reference; Scheduled tasks; Tools reference ([Monitor tool](https://code.claude.com/docs/en/tools-reference#monitor-tool)); Agent view ([Manage sessions from the shell](https://code.claude.com/docs/en/agent-view#manage-sessions-from-the-shell)); `claude --help`.

Turns that Claude Code starts on its own still run hooks. The `UserPromptSubmit` section lists three such cases: "A session-scoped scheduled task firing, including a `/loop` iteration", "A background subagent reporting back to the session that started it", and "A message another session sends to your main conversation". Whether it fires for a background Bash completion or an `asyncRewake` wake is not stated.

## Contradicts or complicates the design

Nothing in the docs contradicts the two basic assumptions: a PreToolUse hook can deny with a reason in every permission mode, and a Stop hook can block with a reason. The following points complicate building on them.

1. **A Stop block cannot wait indefinitely for worker results.** A synchronous Stop hook holds the turn open only until its timeout (600 s by default), then the stop goes through silently, and `onFailure` cannot change that for Stop. Results that arrive after the session went idle need a separate wake path (a background Bash waiter, an `asyncRewake` hook, or cross-session messaging). Stop-block alone only covers results that are already queued, or arrive within the timeout.
2. **The 8-block cap.** If the orchestrator answers eight handovers in a row with text and no tool call, the ninth block is overridden and the turn ends with a warning. Any tool call resets the count; `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` raises or disables it.
3. **herdmux's own Stop hook cannot see the orchestrator's block.** Both hooks run in parallel on the same event. The plugin's Stop hook (`hook.sh claude stop`, handled by `on_stop` in `src/cli/hook/handlers/run.rs`) ends the turn in herdmux's state, marks the pane unread and sends the desktop notification on every firing, including the ones the orchestrator's hook blocks. A continuation after a block is not among the documented triggers of `UserPromptSubmit`, so nothing resets that state until the next tool event. The only signal Claude Code gives is `stop_hook_active: true` on the following Stop, which does not name the hook. The block decision and the status update need to live in one handler, or share state outside Claude Code.
4. **PreToolUse deny fails open by default.** A crash, a wrong path, a non-0/non-2 exit code, stray stdout before the JSON, or a timeout lets the tool call run. A guard hook needs `"onFailure": "block"` (v2.1.295+), and the design should state a minimum Claude Code version.
5. **PreToolUse is not the only route to edits and commands.** Skill-injected shell commands, `@` file mentions, `NotebookEdit`, MCP tools, Monitor (covered by a `Bash` matcher only from v2.1.314) and the PowerShell tool are outside a naive `Bash|Edit|Write` matcher. The docs recommend the permission system for hard limits; `claude --help` offers `--tools`, `--disallowedTools` and `--permission-mode`, and `permissions.deny` can go in the same `--settings` payload. Deny rules and a hook deny combine (deny rules are evaluated regardless of the hook).
6. **A mod can overrule a hook deny on an unmanaged machine** (no managed settings, no Team or Enterprise login). Only relevant if the user installs a mod that handles `tool.check`.
7. **Hooks passed with `--settings` do not run under `--bare`**, and user hooks are off under `disableAllHooks` or a managed `allowManagedHooksOnly` (and under `--safe-mode`, as far as `claude --help` describes it). The orchestrator launcher must not combine `--settings` hooks with `--bare`.
8. **Handover text is size-limited and wording-sensitive.** `additionalContext` is capped at 10,000 characters (the rest goes to a file Claude is not told to read); a cap on `reason` is undocumented. The docs warn that imperative, system-sounding hook text can trip prompt-injection defenses. Worker output passed through verbatim is the risky case. Handing over a short factual note plus a file path is the documented-safe shape.
9. **`decision: "block"` is rendered as a hook error.** For a hook that is "working as designed", the docs point to `hookSpecificOutput.additionalContext` (v2.1.163+), which continues the turn and is labeled `Stop hook feedback`.
10. **`subagent_type` may be absent** from an Agent call, so a policy keyed on it needs a default branch. In-process subagents inherit the session's hooks, with `agent_id` / `agent_type` set.
11. **Claude Code now ships cross-session messaging** (v2.1.224+): sessions on one machine message each other, an idle receiver starts a new turn, and `notify_when_idle` reports when another session goes idle. This overlaps with "hand the orchestrator queued results from workers" and may be a simpler transport than a Stop-hook queue. Its catch: a receiving session in bypass mode holds messages for approval unless `crossSessionInbound` is `accept`.
12. **`asyncRewake` starts one process per firing.** If it is put on `Stop`, every stop (including the one after each wake) starts another waiter, so the waiter has to be idempotent or single-instance.

## Needs a live test

None of these were run. Each needs a throwaway interactive session on v2.1.332 with `--debug-file` set.

1. **Deny under bypass.** Start `claude --dangerously-skip-permissions --settings <file>` where the file registers a `PreToolUse` hook on `Bash|Edit|Write|NotebookEdit` that prints the deny JSON from section 1a. Ask for `touch /tmp/probe` and for a file edit. Expect both refused and the reason quoted back by the model. Repeat with the hook script deleted, once without and once with `"onFailure": "block"`, to confirm fail-open versus fail-closed.
2. **Agent `tool_input` shape.** Register a `PreToolUse` hook on `Agent` that appends stdin to a log file and exits 0. Ask for (a) an `Explore` subagent, (b) "a subagent" with no type named, (c) a fork, (d) a background subagent. Record whether `subagent_type` is present in each and which extra keys appear (`run_in_background`, `name`, `isolation`). Also check whether a matcher of `Task` fires.
3. **All three sources fire, in parallel.** With the plugin enabled, add a `Stop` hook to `~/.claude/settings.json` and another through `--settings`; each appends its label, PID and start/end timestamps to a log and sleeps 3 seconds. Expect three entries per stop with overlapping intervals. Check `/hooks` lists all three.
4. **Two Stop hooks, mixed decisions.** Hook A blocks with reason "A", hook B (a) exits 0 silently, (b) blocks with reason "B". Read the transcript to see which reason or reasons the model receives. Log `stop_hook_active` in both hooks on the following Stop.
5. **Block cap.** A Stop hook that always blocks with "reply with the single word ok, do not call tools". Count continuations until the override (expect 8) and note the warning text. Repeat with a reason that makes Claude call a tool each time (expect no cap), and with `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` set through the `env` block of `--settings`.
6. **Long Stop hook.** Stop hook that sleeps 300 seconds and then blocks. Observe the interface while it waits, press `Esc` in one run (does the turn end, is the hook process killed?), type a prompt in another run (is it queued?). Then set `"timeout": 900` with a 700-second sleep to confirm waits beyond 10 minutes, and `"timeout": 5` with a 30-second sleep to confirm the stop goes through on timeout and what notice appears.
7. **Size of `reason`.** Block with a 50,000-character `reason`, then the same text as `additionalContext`. Check what reaches the model in each case (full text, truncation, or file path plus preview).
8. **Background Bash wake after Stop.** Ask Claude to run `sleep 60; echo worker-done` with `run_in_background` and then end its turn. Confirm the Stop input lists it under `background_tasks`, that a new turn starts by itself after about 60 seconds with no keystroke, and whether `UserPromptSubmit` and `Stop` fire for that turn. Repeat with the orchestrator's deny hook active and the waiter command allow-listed.
9. **`asyncRewake` on Stop.** Register `{"type": "command", "command": "sleep 30; echo 'worker 2 finished' >&2; exit 2", "asyncRewake": true, "timeout": 900}` on `Stop`. Confirm the session goes idle, then wakes after 30 seconds with the text as a system reminder. Check whether the stop after the woken turn starts a second waiter, what happens to a pending waiter when the user types first, and when the session exits.
10. **Inbox socket from an unrelated process.** Read the `Peer address` from `/status` in an idle session. Capture one real message line by having a second Claude session `SendMessage` to it while proxying the socket (for example with `socat -v`), then replay that line from a plain shell. Check delivery to an idle session in default mode, in bypass mode, and in bypass mode with `crossSessionInbound: "accept"` passed through `--settings`.
11. **Workspace trust and `--settings` hooks.** In a directory that was never trusted, start an interactive session with a `--settings` PreToolUse deny hook and check whether the hook is active before and after the trust dialog.
