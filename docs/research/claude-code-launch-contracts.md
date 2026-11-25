# Claude Code launch contracts: flags, permission modes, session ids

Research for issue #12. It answers what the current Claude Code docs and the installed `claude` CLI guarantee for a session launched as

```
claude --settings <generated file> --disallowedTools Edit,Write,NotebookEdit,Agent --append-system-prompt <rules>
```

and for worker sessions launched with a permission mode.

- **Checked on:** 2026-11-25
- **Claude Code version:** 2.1.332 (`claude --version` prints `2.1.332 (Claude Code)`). The newest changelog entry is also 2.1.332, dated November 25, 2026, so the docs and the installed binary describe the same release.

## Sources and method

- **Installed CLI:** `claude --version`, `claude --help`, `claude auto-mode --help`, `claude agents --help`.
- **Official docs:** <https://code.claude.com/docs/en/>. The old `docs.anthropic.com/en/docs/claude-code/...` URLs answer `301 Moved Permanently` to this site, so this is the current home. Pages were read as raw Markdown (append `.md` to a page URL).
- **Changelog:** <https://code.claude.com/docs/en/changelog>, generated from `CHANGELOG.md` in `anthropics/claude-code`.
- No nested `claude` session was started. Where the docs and the help text do not settle a point, it is marked unverified and listed under [Needs a live test](#needs-a-live-test).

Status labels used below:

- **Verified (docs)**: stated on a current docs page.
- **Verified (CLI help)**: shown by the 2.1.332 help output.
- **Unverified**: not settled by either. Some of these are strong inferences; they are still labelled unverified.

Quotes are verbatim unless marked as a paraphrase.

## 1. `--settings`

### Answer

A file passed with `--settings` is its own level in the settings stack. It sits below managed settings and above project-local, shared-project and user settings. A scalar key in it overrides the same key in the files below; keys it leaves out keep their file values; list keys merge. It lasts for one session and writes to no file.

Hooks are not overridden. Hooks from every settings level are combined, and plugin hooks are registered separately when the plugin loads. So user-level hooks and plugin hooks keep firing next to the hooks in the `--settings` file.

### Evidence

| Claim | Status | Source |
| :- | :- | :- |
| Precedence, highest first: managed, command line (`--settings`), project local, shared project, user. "A key you set there overrides the same key in your project and user settings files, and a key you leave out keeps its value from those files." | Verified (docs) | <https://code.claude.com/docs/en/settings#settings-precedence> |
| "Values you set here override the same keys in your `settings.json` files for this session, but most lists merge with theirs. Keys you omit keep their file-based values. The file must be a regular file no larger than 2 MiB." | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#cli-flags> (`--settings` row) |
| `--settings <file-or-json>`: "Settings file or JSON string to load more settings from" | Verified (CLI help) | `claude --help` |
| "When you set the same list key, such as `permissions.allow`, in more than one file, Claude Code combines the lists instead of picking one" | Verified (docs) | <https://code.claude.com/docs/en/settings#lists-merge-instead-of-overriding> |
| `hooks` key: "**Scope**: Any file. Hooks merge across files rather than replacing each other, and hooks from managed settings can't be removed from other files." | Verified (docs) | <https://code.claude.com/docs/en/settings-reference#hooks> |
| "Hook entries merge across settings levels rather than replacing each other" | Verified (docs) | <https://code.claude.com/docs/en/hooks#hook-locations> |
| Plugin hooks: "Claude Code registers them when a session loads the plugin, and they fire on their events from then on." | Verified (docs) | <https://code.claude.com/docs/en/plugins/components#when-plugin-hooks-fire> |
| Whether a plugin loads is decided by `enabledPlugins`. The `--settings` value is the `flag` source, above `user`, `project` and `local`, below `managed`. "These sources merge key by key." A source that does not mention a plugin id leaves the lower value in effect. | Verified (docs) | <https://code.claude.com/docs/en/plugins/loading#find-where-a-plugin-is-enabled> |
| "When an event fires, its matching hooks run in parallel." "If you define the same handler in more than one settings file, it runs once. A plugin's or skill's copy of the same handler stays separate." | Verified (docs) | <https://code.claude.com/docs/en/hooks#hook-handler-fields> |
| Several `PreToolUse` hooks with different decisions: "precedence is `deny` > `defer` > `ask` > `allow`". Every matching hook runs to completion; one hook's deny does not stop the others' side effects. | Verified (docs) | <https://code.claude.com/docs/en/hooks#pretooluse-decision-control>, <https://code.claude.com/docs/en/hooks-guide#combine-results-from-multiple-hooks> |
| Hooks passed with `--settings` exist as a concept: "Hooks still don't run in bare mode when you pass them with `--settings`, or in the `hooks/hooks.json` [...] of a plugin you load with a flag." | Verified (docs) | <https://code.claude.com/docs/en/headless#start-faster-with-bare-mode> |
| The exact three-way case (hooks in a `--settings` file, in user settings and in a plugin, all for one event) is not shown as a worked example. The "Hook locations" table lists user, project, local, managed, plugin, skill and subagent sources and does not name `--settings`. The answer above follows from the rows above. | Unverified as an observed behavior | See test T1 |

### What can still switch hooks off

All verified (docs):

- `disableAllHooks: true`. It is resolved by normal precedence, so a value in the `--settings` file outranks user, project and local files. It disables "user, project, local, and plugin hooks"; managed hooks keep running. <https://code.claude.com/docs/en/settings-reference#disableallhooks>
- Managed `allowManagedHooksOnly: true` blocks "user, project, and local hooks, hooks and mods from other installed plugins". <https://code.claude.com/docs/en/settings-reference#allowmanagedhooksonly>
- `--bare` skips hooks, including those passed with `--settings` and those of plugins loaded by flag. `--safe-mode` disables hooks and installed plugins. (`claude --help`; headless page above.)
- `--restricted` "ignores user, project and local settings files (managed settings and --settings still apply)", so user-level hooks would not load. (`claude --help`)
- `--setting-sources` without `user` drops the user file.

### Other properties of a `--settings` file worth knowing

All verified (docs):

- **Not every key is accepted.** "With `--settings`, you can't set `Managed` or `Global config` keys or some user settings keys, such as `prependPlugins`." <https://code.claude.com/docs/en/settings#change-a-setting-for-one-session>
- **Rule paths anchor at the file's directory.** A `/path` pattern in a rule defined in "A file passed with `--settings <file>`" resolves to `<directory of file>/path`, not to the project. Use `//absolute` or `~/` forms, or a plain relative `path`. <https://code.claude.com/docs/en/permissions#where-a-pattern-anchors>
- **The file is a protected path.** The protected-files list includes "A file you passed to `--settings`, `--mcp-config`, or `--agents` when you started the session". Writes to it prompt in Manual and `acceptEdits`, go to the classifier in `auto`, are denied in `dontAsk`. <https://code.claude.com/docs/en/permission-modes#protected-paths>
- **Deny rules from any level win.** "If a tool is denied at any level, no other level can allow it." <https://code.claude.com/docs/en/permissions#settings-precedence>
- **Not restored on resume.** See point 5.
- **Live reload is not promised for it.** "The reload covers user, project, local, and managed settings." The `--settings` file is not in that list. <https://code.claude.com/docs/en/settings#when-edits-take-effect> Whether an edit to the generated file reaches a running session is unverified (test T12).

## 2. Tool restrictions

### Answer

`--disallowedTools` adds deny rules for one session. A bare tool name removes the tool from Claude's context; a scoped rule keeps the tool and denies matching calls. Deny rules beat allow rules from every level and in every permission mode.

`Agent(Explore)` is real rule syntax, but it is a way to **deny** one subagent type. It cannot re-allow one type on top of a bare `Agent` deny: an allow rule cannot carve an exception out of a deny rule. So `--disallowedTools Edit,Write,NotebookEdit,Agent` removes all subagent spawning, Explore included.

There are three documented ways to permit only some subagent types. A `PreToolUse` hook is one of them, not the only one:

1. Deny the unwanted types one by one (`Agent(general-purpose)`, `Agent(Plan)`, ...). This is a deny list, so new, custom and plugin agent types pass unless listed.
2. Run the session as a main-thread agent (`claude --agent <name>`) whose `tools` field contains `Agent(Explore)`. This is a true allowlist, and it only exists for a main-thread agent.
3. A `PreToolUse` hook matched on `Agent` that reads `tool_input.subagent_type`.

### Evidence

| Claim | Status | Source |
| :- | :- | :- |
| `--disallowedTools, --disallowed-tools <tools...>`: "Comma or space-separated list of tool names to deny (e.g. "Bash(git *) Edit")" | Verified (CLI help) | `claude --help` |
| "Deny rules. A bare tool name removes the matching tools from Claude's context: `"Edit"` removes Edit, `"*"` removes every tool [...]. A scoped rule such as `Bash(rm *)` leaves the tool available and denies only calls that match as written." | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#cli-flags> (`--disallowedTools` row) |
| "Rules are evaluated in order: deny, then ask, then allow." "An allow rule can't carve an exception out of a deny rule." | Verified (docs) | <https://code.claude.com/docs/en/permissions#manage-permissions> |
| "Deny rules block in every mode, including `bypassPermissions`." | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#available-modes> |
| "Use `Agent(AgentName)` rules to control which subagents Claude can use [...] Add these rules to the `deny` array in your settings or use the `--disallowedTools` CLI flag to disable specific agents." Example: `claude --disallowedTools "Agent(Explore)"`. | Verified (docs) | <https://code.claude.com/docs/en/permissions#agent-subagents>, <https://code.claude.com/docs/en/sub-agents#disable-specific-subagents> |
| Built-in subagent types: Explore, Plan, general-purpose, plus `claude`, `statusline-setup`, `claude-code-guide`, `web-fetch`. Forks are denied with `Agent(fork)`. "To prevent Claude from delegating to any subagent, deny the `Agent` tool itself". | Verified (docs) | <https://code.claude.com/docs/en/sub-agents#built-in-subagents>, <https://code.claude.com/docs/en/sub-agents#turn-fork-mode-off> |
| Main-thread allowlist: "When an agent runs as the main thread with `claude --agent` [...] To restrict which subagent types it can spawn, use `Agent(agent_type)` syntax in the `tools` field." "This is an allowlist: only the `worker` and `researcher` subagents can be spawned. If the agent tries to spawn any other type, the request fails". "The `Agent(agent_type)` allowlist syntax applies only to an agent running as the main thread with `claude --agent`." | Verified (docs) | <https://code.claude.com/docs/en/sub-agents#restrict-which-subagents-can-be-spawned> |
| A main-thread agent can be defined in `--agents` JSON, `.claude/agents/`, `~/.claude/agents/` or a plugin's `agents/` directory. A non-empty agent prompt "replaces the default Claude Code system prompt entirely"; with an empty `prompt` (v2.1.281+) "the session's system prompt is left unchanged". | Verified (docs) | <https://code.claude.com/docs/en/sub-agents#choose-the-subagent-scope>, <https://code.claude.com/docs/en/sub-agents#invoke-subagents-explicitly> |
| A `PreToolUse` hook for the `Agent` tool receives `tool_input.subagent_type` (example value `"Explore"`), with `prompt`, `description` and `model`. | Verified (docs) | <https://code.claude.com/docs/en/hooks#pretooluse-input> (Agent) |
| Deny and ask rules can also match one top-level input parameter, `Tool(param:value)`, with `*` wildcards and no negation. "A parameter the model omits is never matched". | Verified (docs) | <https://code.claude.com/docs/en/permissions#match-by-input-parameter> |
| Restrictions reach subagents: built-in subagents each inherit "the parent conversation's permission rules"; subagents inherit the tools "available in the main conversation"; hooks from settings files and plugins "also run inside subagents", with `agent_id` and `agent_type` in the input. | Verified (docs) | <https://code.claude.com/docs/en/sub-agents#built-in-subagents>, <https://code.claude.com/docs/en/sub-agents#available-tools>, <https://code.claude.com/docs/en/hooks#hook-locations> |
| "PreToolUse hook decisions don't bypass permission rules": a matching deny rule blocks even when a hook returned `"allow"`. A hook that blocks takes precedence over allow rules. | Verified (docs) | <https://code.claude.com/docs/en/permissions#precedence-among-rules-hooks-and-mods> |
| `--tools` is the allowlist counterpart for built-in tools ("Restrict which built-in tools Claude can use"); it does not affect MCP tools. | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#cli-flags> (`--tools` row) |
| Whether built-in type names such as `Explore` are accepted inside `Agent(...)` in a main-thread agent's `tools` (the docs example uses custom agent names). | Unverified | Test T4 |
| Whether `Agent(general-purpose)` as a deny rule also blocks an Agent call that omits `subagent_type` (such a call falls back to `general-purpose`). | Unverified | Test T3 |

### Two side effects of removing or blocking `Agent`

- **Web page fetching can depend on the Agent tool.** "Your session can use the subagent when you're signed in with a claude.ai account on Claude Code v2.1.287 or later." In such a session Claude "calls the Agent tool to pass `web-fetch` the URL", and "the main conversation has no `WebFetch` tool of its own". The docs say that with a `PreToolUse` hook that blocks `Agent` calls "the page isn't fetched", and the fix is the deny rule `Agent(web-fetch)`, after which `tools` "lists `WebFetch` again". Verified (docs): <https://code.claude.com/docs/en/tools-reference#web-fetch-subagent>, <https://code.claude.com/docs/en/sub-agents#available-tools>. What a bare `Agent` deny does to WebFetch in such a session is not stated: unverified (test T2).
- **Removing the edit tools is not a write guard.** A session that keeps Bash can still change files. The docs say so for a tool allowlist ("has no Edit, Write, or MCP tools but can still change files through Bash", <https://code.claude.com/docs/en/sub-agents#restrict-which-tools-a-subagent-can-use>). Path-scoped `Edit(...)` deny rules do extend to redirection targets and to file commands Claude Code recognizes in Bash (`sed`, `tee`, ...), but "don't apply to arbitrary subprocesses" (<https://code.claude.com/docs/en/permissions#what-read-and-edit-rules-cover>). Whether a bare `Edit` deny has any effect on Bash is not stated: unverified (test T6).

## 3. `--append-system-prompt`

### Answer

It works in interactive mode. It appends to the default system prompt and keeps the default tool guidance.

It survives resume and compaction only under conditions:

- By default the system prompt is built once, on the conversation's first request, flag text included, and recorded in the session. Every later request reuses that record, including after `--resume` or `--continue`, **until the conversation is compacted**.
- At compaction the prompt is rebuilt from the flags of the **current launch**.

So the text survives compaction in the process that was launched with the flag. After a resume without the flag, the text stays in force until the next compaction and is then gone. After a resume with different text, the old text stays in force until the next compaction. To be safe across resumes, pass the same flag on every launch.

### Evidence

| Claim | Status | Source |
| :- | :- | :- |
| "Claude Code provides five flags for customizing the system prompt. [...] All five work in both interactive and non-interactive modes." | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#system-prompt-flags> |
| `--append-system-prompt <prompt>`: "Add text to the end of the default system prompt". No "only works with --print" note, unlike the flags that have one. | Verified (CLI help) | `claude --help` |
| Changelog 1.0.51: "`--append-system-prompt` can now be used in interactive mode, not just --print/-p." | Verified (docs) | <https://code.claude.com/docs/en/changelog> |
| "By default, Claude Code builds the system prompt once, on a conversation's first request, with the text from any system prompt flags applied, and records it in the session. Until the conversation is compacted, every later request uses that recorded prompt, including after you return to the conversation with `--resume` or `--continue`. If you pass different system prompt flag text, or none, on that later launch, it takes effect once the conversation is compacted or when you start a new conversation." | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#system-prompt-flags-in-resumed-conversations> |
| `--system-prompt-snapshot <on\|off>`: "on (the default, except under --bare outside cloud and background sessions): the prompt is rendered on the conversation's first request — a --system-prompt or --append-system-prompt included — sent, and recorded; every later request and resume sends the record as-is, even when a later launch passes different text, until the conversation is compacted. off: never record; the prompt is rendered fresh every request". | Verified (CLI help) | `claude --help` |
| After compaction, the table row "System prompt and output style" reads "Both still apply". | Verified (docs) | <https://code.claude.com/docs/en/context-window#what-survives-compaction> |
| Changelog 2.1.328: "Fixed automatic compaction reusing the session's earlier system prompt instead of rebuilding it the way `/compact` does". Before that version, automatic compaction did not rebuild the prompt. | Verified (docs) | <https://code.claude.com/docs/en/changelog> |
| `--system-prompt-snapshot` needs v2.1.257 or later. "Before v2.1.265, passing any of the system prompt flags also turned recording off unless you passed `--system-prompt-snapshot on`." | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#system-prompt-flags-in-resumed-conversations> |
| The appended text does not reach non-fork subagents: their system prompt comes from their own definition. `--append-subagent-system-prompt` exists but "Only applies in non-interactive mode with `-p`". A fork "sees the same system prompt [...] as its parent conversation". | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#cli-flags>, <https://code.claude.com/docs/en/sub-agents#fork-the-current-conversation> |
| Text in the system prompt is guidance, not enforcement: "Permission rules are enforced by Claude Code, not by the model. Instructions in your prompt or `CLAUDE.md` shape what Claude tries to do, but they don't change these rules." | Verified (docs) | <https://code.claude.com/docs/en/permissions#manage-permissions> |
| After `/clear` the flag text of the running process applies to the new conversation. The docs say the flag text applies "when you start a new conversation" and that `/clear` starts one, but no sentence joins the two. | Unverified | Test T7 |
| The three resume cases in the answer are read off the quoted rule, not observed. | Unverified as an observed behavior | Test T7 |

## 4. Permission modes

### Answer

**Values.** The 2.1.332 help lists `acceptEdits`, `auto`, `bypassPermissions`, `manual`, `dontAsk`, `plan`. `manual` is an alias for `default`; both are accepted. Hook payloads always report `"default"`, never `"manual"`.

**Auto mode exists.** A separate classifier model reviews actions before they run and blocks the ones it judges risky; there are no routine permission prompts. It is available on all plans, subject to the model, the provider and an administrator switch. Since v2.1.283 it is the built-in starting mode of interactive terminal sessions, so a worker started with no flag is already in auto mode when auto mode is available.

**No permission mode confines edits or commands to the working directory.** Modes decide whether Claude asks; they are not a boundary. `acceptEdits` and `auto` only limit what is approved *without a check* to the working directory. Confinement comes from two settings that work in every mode, and from the Bash sandbox:

- `permissions.blockWritesOutsideWorkingDirectories` (file tools, v2.1.314+)
- `permissions.blockReadsOutsideWorkingDirectories` (file tools, v2.1.257+)
- the Bash sandbox (`sandbox.enabled`) for shell commands

### Evidence: values and auto mode

| Claim | Status | Source |
| :- | :- | :- |
| `--permission-mode <mode>`: choices "acceptEdits", "auto", "bypassPermissions", "manual", "dontAsk", "plan" | Verified (CLI help) | `claude --help` |
| "Accepts `default`, `acceptEdits`, `plan`, `auto`, `dontAsk`, `bypassPermissions`, or `manual` as an alias for `default`. [...] `claude --help` lists it in place of `default`, and both values work." (`manual` needs v2.1.200+.) | Verified (docs) | <https://code.claude.com/docs/en/cli-reference#cli-flags> (`--permission-mode` row) |
| Hook field `permission_mode`: "The mode labeled **Manual** arrives as `"default"`, never as `"manual"`". | Verified (docs) | <https://code.claude.com/docs/en/hooks#common-input-fields> |
| "Auto mode lets Claude execute without routine permission prompts. A separate classifier model reviews actions before they run and blocks the ones it judges risky." "Auto mode reduces permission prompts but does not guarantee safety." | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#eliminate-prompts-with-auto-mode> |
| Who can use it: "**Plan**: All plans." On Team and Enterprise an administrator can turn it off with `permissions.disableAutoMode: "disable"`. Models on the Anthropic API: "Claude Opus 4.6 or later, Sonnet 4.6 or later, Haiku 5.5, or a Fable model"; on Bedrock, Google Cloud's Agent Platform and Foundry: "only Claude Sonnet 5 or later, Opus 4.7 or later, Haiku 5.5, and the Fable models". Anthropic can also turn it off server-side. | Verified (docs) | same page |
| "With Claude Code v2.1.283 or later, auto mode is the built-in starting permission mode for interactive terminal and VS Code sessions on every plan and provider." `claude -p` and Agent SDK runs start in Manual (`default`) unless told otherwise. (The changelog lists the every-plan change under 2.1.284.) | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#which-mode-a-session-starts-in> |
| Starting mode is taken from, in order: the `--permission-mode` flag, `permissions.defaultMode` in a settings file, the built-in default. `"auto"` set in `.claude/settings.json` or `.claude/settings.local.json` does not take effect. | Verified (docs) | same section |
| "When the flag, a settings file, or the built-in default selects `auto` but auto mode isn't available to the session, Claude Code starts the session in Manual instead." | Verified (docs) | same section |
| Decision order in auto mode: allow/ask/deny rules first; then "Read-only actions and file edits in your working directory are auto-approved"; "Everything else goes to the classifier". Content-scoped ask rules still prompt. On entering auto mode, broad allow rules such as `Bash(*)` and all `Agent` allow rules are dropped. | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#how-auto-mode-evaluates-actions> |
| Fallback: "if the classifier blocks an action 3 times in a row or 20 times total, auto mode pauses and Claude Code resumes prompting." In a `-p` run with no prompt tool, the action does not run and Claude keeps working. | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#when-auto-mode-falls-back> |
| `permissions.denyInsteadOfPrompting: true` (user or managed settings, or `--settings`; v2.1.319+) denies a call that would otherwise wait on a prompt, so an unattended session keeps going. | Verified (docs) | <https://code.claude.com/docs/en/settings-reference#permissions-denyinsteadofprompting> |
| Subagents under auto mode: the classifier checks the task at spawn, each action, and the final report; "Any `permissionMode` in the subagent's frontmatter is ignored." | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#how-auto-mode-evaluates-actions> |
| The default block list includes "Launching an autonomous agent loop that runs without human approval or a sandbox, such as one started with `--dangerously-skip-permissions` or `--no-sandbox`" and "Sending keystrokes to Claude Code's own tmux pane to drive its own interface". The default allow list includes "Messages between agents working together in the same multi-agent session". | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#what-the-classifier-blocks-by-default> |
| `claude auto-mode defaults` prints the built-in rule lists as JSON; `claude auto-mode config` prints the effective config. | Verified (CLI help) | `claude auto-mode --help` |
| Cost: "Classifier calls count toward your token usage on Enterprise plans. They also count on accounts that use the Claude API [...]". Where the server reviews actions as part of the session's own requests, "there are no separate classifier calls to count". | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#how-auto-mode-evaluates-actions> (Cost and latency) |

### Evidence: confinement to the working directory

| Claim | Status | Source |
| :- | :- | :- |
| "Permission modes decide whether Claude asks before an action, and the Bash sandbox and outer isolation boundaries decide what an action can reach once it runs." | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#common-setups> |
| `acceptEdits`: "auto-approval applies only to paths inside your working directory or `additionalDirectories`". Paths outside that scope "still prompt"; they are not refused. | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#auto-approve-file-edits-with-acceptedits-mode> |
| `auto`: edits in the working directory are auto-approved; edits elsewhere go to the classifier, which "trusts your working directory". File reads outside the working directories run without a prompt, after a one-time question in an interactive terminal session. | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#what-the-classifier-blocks-by-default>, <https://code.claude.com/docs/en/permission-modes#the-first-read-outside-the-working-directories> |
| `dontAsk`: "auto-denies every tool call that would otherwise prompt you". With an `Edit(*)` allow rule the pre-approval covers only the working directories, but: "Don't rely on a file-tool `(*)` allow rule to keep the tool in the working directories." | Verified (docs) | <https://code.claude.com/docs/en/permission-modes#allow-only-pre-approved-tools-with-dontask-mode>, <https://code.claude.com/docs/en/permissions#allow-a-file-tool-outside-the-working-directories> |
| `permissions.blockWritesOutsideWorkingDirectories`: "Make the `Write`, `Edit`, and `NotebookEdit` tools refuse paths outside your working directories in every permission mode, including `bypassPermissions` [...]. The key doesn't limit shell commands, MCP tools, or the programs hooks run." It also removes `EnterWorktree` and `ExitWorktree`. "A `true` in any file the session loads applies". Requires v2.1.314+. | Verified (docs) | <https://code.claude.com/docs/en/settings-reference#permissions-blockwritesoutsideworkingdirectories> |
| `permissions.blockReadsOutsideWorkingDirectories`: file tools refuse reads outside the working directories in every mode. Requires v2.1.257+. | Verified (docs) | <https://code.claude.com/docs/en/settings-reference#permissions-blockreadsoutsideworkingdirectories> |
| Bash sandbox: off by default. When on, sandboxed commands can by default write only to the working directory, a per-user temp directory and added directories, and can read "the entire computer, except certain denied directories". Enforced by the OS (Seatbelt on macOS, bubblewrap on Linux and WSL2). If the platform cannot sandbox, commands run unsandboxed unless `sandbox.failIfUnavailable` is `true`. | Verified (docs) | <https://code.claude.com/docs/en/sandboxing#filesystem-isolation>, <https://code.claude.com/docs/en/sandboxing#what-the-sandbox-restricts> |
| `--restricted` (v2.1.248+) "confines the file tools to the working directories", removes the command-running tools and WebFetch, and ignores user, project and local settings files. It is aimed at evaluation harnesses. | Verified (CLI help), Verified (docs) | `claude --help`; <https://code.claude.com/docs/en/cli-reference#cli-flags> |
| Whether the two `block...OutsideWorkingDirectories` keys take effect from a `--settings` file. The docs say "any file the session loads", which reads as yes, but name no `--settings` example. | Unverified | Test T11 |

## 5. Sessions

### Answer

- **`claude --resume <id>` keeps the session id.** `--fork-session` and `/branch` create a new id. The docs put the `/fork` background copy and a conversation moved to the background in the same `fork` category, "a new session forked from an existing one".
- **`/clear` starts a new session with a new id.** The old session stays on disk and can be resumed. `SessionEnd` fires with reason `clear`, then `SessionStart` fires with source `clear`.
- **Compaction** fires `PreCompact`, `PostCompact`, then `SessionStart` with source `compact`. The docs describe it as continuing the same conversation in the same transcript, which implies the same id, but no sentence says the id is unchanged. Treat that as unverified until tested.
- **`SessionStart` sources:** `startup`, `resume`, `clear`, `compact`, `fork`.
- **Launch flags on resume:** `--settings` and `--disallowedTools` are not restored and must be passed again. `--append-system-prompt` is covered by the snapshot rule in point 3: pass it again as well. The permission mode and a `--agent` choice are restored, with exceptions.

### Evidence: session id

| Claim | Status | Source |
| :- | :- | :- |
| "Resuming a session with `claude --continue` or `claude --resume` reopens it under the same session ID and appends new messages to the existing conversation. Forking with `--fork-session` or `/branch` copies the history into a new session ID, leaving the original unchanged." | Verified (docs) | <https://code.claude.com/docs/en/how-claude-code-works#resume-or-fork-sessions> |
| `--fork-session`: "When resuming, create a new session ID instead of reusing the original (use with --resume or --continue)" | Verified (CLI help) | `claude --help` |
| `--session-id <uuid>`: "Use a specific session ID for the conversation (must be a valid UUID)". The id can be chosen at launch instead of learned from a hook. | Verified (CLI help) | `claude --help` |
| "Running `/clear` starts a new session; the previous one stays stored and is available via `/resume`." | Verified (docs) | <https://code.claude.com/docs/en/glossary#session> |
| `CLAUDE_CODE_SESSION_ID` is set in Bash and hook subprocesses; it "matches the `session_id` field in the hook JSON input and is updated on `/clear`". On `--resume <session-id>` an MCP server subprocess "receives the resumed ID, matching hooks and Bash". | Verified (docs) | <https://code.claude.com/docs/en/env-vars> |
| `/clear`: "Start a new conversation with empty context. [...] To free up context while continuing the same conversation, use `/compact` instead." | Verified (docs) | <https://code.claude.com/docs/en/commands> |
| A compacted session is resumed from the same transcript: "the conversation opens at a `Conversation compacted` row". Transcripts are stored as `~/.claude/projects/<project>/<session-id>.jsonl`. | Verified (docs) | <https://code.claude.com/docs/en/sessions#what-a-resumed-session-restores>, <https://code.claude.com/docs/en/sessions#where-transcripts-are-stored> |
| The `session_id` in hook payloads is identical before and after a compaction. | Unverified (implied by the two rows above, never stated) | Test T8 |
| On `/clear`, `SessionEnd` carries the old id and `SessionStart` the new id. No documented field links the new session to the one it replaced. | Unverified | Test T8 |
| "If you resume the same session in two terminals [...] both write to one transcript. When you resume that session later, messages from one of them can be missing." | Verified (docs) | <https://code.claude.com/docs/en/sessions#branch-a-session> |
| `claude --resume <id>` on a background session that is still running attaches to it instead of loading the transcript; with configuration flags such as `--permission-mode` or `--settings` on the command line it "sends nothing and exits with status 1". | Verified (docs) | <https://code.claude.com/docs/en/sessions#resume-a-running-background-session> |
| `CLAUDE_CODE_RESUME_HINT_COMMAND` (v2.1.323+): a wrapper can set it so the exit hint prints `mytool --resume <session-id>` instead of `claude --resume <session-id>`. | Verified (docs) | <https://code.claude.com/docs/en/env-vars> |

### Evidence: hook events

| Claim | Status | Source |
| :- | :- | :- |
| `SessionStart` matcher and `source` values: `startup` (new session); `resume` (`--resume`, `--continue`, or `/resume`); `clear` (`/clear`); `compact` ("Auto or manual compaction"); `fork` ("`--fork-session` with `--resume` or `--continue`, the `/fork` background copy, `/branch`, or a conversation you move to the background"). | Verified (docs) | <https://code.claude.com/docs/en/hooks#sessionstart> |
| `SessionEnd` reasons: `clear`, `resume` ("Session switched via interactive `/resume`"), `logout`, `prompt_input_exit`, `other`. | Verified (docs) | <https://code.claude.com/docs/en/hooks#sessionend> |
| `PreCompact` and `PostCompact` fire with trigger `manual` (`/compact`) or `auto` (auto-compact window and idle compaction). | Verified (docs) | <https://code.claude.com/docs/en/hooks#precompact> |
| `SessionStart` at launch, at a launch-time resume and after `/clear` runs in the background; Claude's first response waits for it. | Verified (docs) | <https://code.claude.com/docs/en/hooks#sessionstart> |

### Evidence: what resume restores

| Claim | Status | Source |
| :- | :- | :- |
| "For any other `claude --continue` or `claude --resume`, pass flags such as these again, because Claude Code doesn't restore them": `--mcp-config`, `--plugin-dir`, `--add-dir`, `--settings`, `--fallback-model`, and "**Tool access**: `--tools`, `--allowedTools`, `--disallowedTools`". | Verified (docs) | <https://code.claude.com/docs/en/sessions#flags-to-pass-again-when-you-resume> |
| "For `--system-prompt` and `--append-system-prompt`, see System prompt flags in resumed conversations." (The snapshot rule in point 3.) | Verified (docs) | same section |
| Exception: a background session keeps its flags when reopened while it runs, or when resumed "by full session ID with `--bg` after it stops". | Verified (docs) | same section |
| Agent: "a session started with `--agent` or the `agent` setting continues as that agent, keeping its tool restrictions and model." If the agent definition can no longer be found, "the session resumes with the default tools and shows a warning". | Verified (docs) | <https://code.claude.com/docs/en/sessions#what-a-resumed-session-restores> |
| Permission mode: a terminal resume by id, by unique name or with `--continue` (not `-p`) "restores the permission mode the session was in", with exceptions. `bypassPermissions` is not restored. `auto` is restored "only when your account still meets the auto mode requirements". `--permission-mode` overrides the restored mode. `claude -p --resume` starts in the mode a new `-p` run would start in. The session picker restores only plan mode. | Verified (docs) | <https://code.claude.com/docs/en/sessions#permission-mode-on-resume> |
| Whether an agent defined only through `--agents` JSON is found again on resume when `--agents` is not passed again. The docs name the session's original directory and the resume directory as the places searched, which suggests it is not. | Unverified | Test T4 |

## Contradicts or complicates the design

1. **`Agent(Explore)` cannot be allowed on top of `--disallowedTools Agent`.** Deny wins and has no exceptions. The design has to pick one of: deny every other type by name (leaky for custom and plugin agent types), run the orchestrator as a main-thread agent with `tools: Agent(Explore), ...` (a real allowlist), or a `PreToolUse` hook on `Agent`. A hook is therefore not the only mechanism.
2. **Blocking `Agent` can break web fetching.** With a claude.ai sign-in on v2.1.287 or later, page fetches go through the `web-fetch` subagent and the Agent tool. A hook that blocks all `Agent` calls stops fetches unless `Agent(web-fetch)` is also denied, which restores the plain WebFetch tool. The effect of a bare `Agent` deny on WebFetch is undocumented.
3. **`--disallowedTools Edit,Write,NotebookEdit` does not make the session read-only.** Bash stays, and Bash can write files. A real write guard needs the Bash sandbox, Bash deny rules or a `PreToolUse` hook on Bash, or no Bash at all (`--tools`).
4. **Resume silently drops the guard unless every flag is passed again.** `--settings` and `--disallowedTools` are not restored. `claude --resume <id>` typed by hand, which is the hint Claude Code prints at exit, yields an unguarded session under the same session id. The launcher must own the resume path (`CLAUDE_CODE_RESUME_HINT_COMMAND` changes the printed hint). Hooks in the generated file vanish in that case too, but user-level and plugin hooks still fire, so they are the only place that can notice a known orchestrator id running without its guard.
5. **The appended rules have a delayed-loss and a delayed-update mode.** Resumed without `--append-system-prompt`, the rules stay until the next compaction and then disappear. Resumed with changed rules, the old text stays until the next compaction unless `--system-prompt-snapshot off` is passed (at a prompt-cache cost). Before 2.1.328, automatic compaction did not rebuild the prompt at all.
6. **System prompt text is not enforcement** and does not reach non-fork subagents in an interactive session. Rules that must hold belong in deny rules or hooks.
7. **A session id is not stable for the life of a pane.** `/clear` mints a new id. `/resume` inside a session switches to another id. `/branch`, `/fork` and moving a conversation to the background report `fork`, which the docs define as a new session (the id change is stated for `/branch` and `--fork-session`, implied for the other two). A state file keyed on the session id has to follow `SessionStart` events, and no documented field links a post-`/clear` session to its predecessor, so the link has to come from somewhere else, such as the tmux pane. `--session-id <uuid>` lets the launcher choose the first id.
8. **"Launch workers in auto" is already the default.** Since v2.1.283 an interactive session with no mode configured starts in auto mode. The same applies to the orchestrator itself unless it is given a `--permission-mode`. Auto mode can be unavailable (model, administrator, server-side switch); the session then starts in Manual with no error, and a worker would sit at prompts. Auto mode also falls back to prompting after 3 blocks in a row or 20 in total. `permissions.denyInsteadOfPrompting` is the documented answer for unattended sessions.
9. **Auto mode has opinions about orchestration.** The built-in block list names launching an agent loop "without human approval or a sandbox" (for example with `--dangerously-skip-permissions`) and sending keystrokes to Claude Code's own tmux pane. An orchestrator in auto mode that starts workers through shell commands has those commands reviewed by the classifier. Whether starting a worker with `--permission-mode auto` in another pane passes is a classifier judgment, not a documented guarantee.
10. **No permission mode confines anything.** If workers must stay inside their working directory, that needs `permissions.blockWritesOutsideWorkingDirectories` for the file tools and the Bash sandbox for commands. The write block also removes the `EnterWorktree` and `ExitWorktree` tools.
11. **Details of a generated settings file.** Plugin hooks and the file's hooks both run, and an identical handler is only de-duplicated between settings files, not against a plugin's copy, so the generated file should carry only orchestrator-specific hooks. `/path` rule patterns anchor at the generated file's directory. The file is a protected path for the session. Live reload of the file is not promised.
12. **Some launch modes remove hooks entirely:** `--bare`, `--safe-mode`, `disableAllHooks`, managed `allowManagedHooksOnly`. A guard built on hooks does not exist in those sessions; deny rules still do.

## Needs a live test

Each test is small and uses a throwaway directory. "Log hook" means a command hook that appends its stdin JSON to a file.

- **T1. Hooks coexist.** With the plugin enabled and a user-level hook present, start `claude --settings /tmp/t1.json --debug hooks`, where `t1.json` holds log hooks for `SessionStart` and `PreToolUse`. Run `/hooks` and one tool call. Expect one entry per source in the logs. Repeat with a handler string identical to the user-level one and expect a single run.
- **T2. Bare `Agent` deny and WebFetch.** Signed in with a claude.ai account, start `claude --disallowedTools Edit,Write,NotebookEdit,Agent`. Ask Claude to list its tools, then to fetch a public page. Record whether WebFetch is present and works.
- **T3. Deny list by type.** Start `claude --disallowedTools "Agent(general-purpose)" "Agent(Plan)" "Agent(claude)" "Agent(fork)" "Agent(claude-code-guide)" "Agent(statusline-setup)"`. Ask for an Explore subagent (expect success), a general-purpose one (expect denial), and one with no type named (record which rule, if any, applies).
- **T4. Main-thread allowlist.** Start `claude --agents '{"orch":{"description":"test","prompt":"","tools":["Agent(Explore)","Read","Grep","Glob","Bash"]}}' --agent orch`. Check that Explore can be spawned and general-purpose cannot, that Edit and Write are absent, and that the default system prompt is intact. Exit, then `claude --resume <id>` with and without the `--agents` flag, and record whether the restriction is restored.
- **T5. Hook on `Agent`.** Register a `PreToolUse` log hook with matcher `Agent` that denies unless `tool_input.subagent_type` is `Explore`. Record the field's value for Explore, for a call with no type, for a fork, and for a web fetch.
- **T6. Writes through Bash.** With `--disallowedTools Edit,Write,NotebookEdit`, ask Claude to run `echo x > probe.txt` and `sed -i 's/x/y/' probe.txt`. Record whether either is blocked.
- **T7. Appended prompt lifetime.** Start `claude --append-system-prompt "When asked for the code word, answer PINEAPPLE."` and ask for the code word at each step: (a) at start; (b) after `/compact`; (c) after `/clear`; (d) after exit and `claude --resume <id>` without the flag, then again after `/compact`; (e) after `claude --resume <id> --append-system-prompt "... answer MANGO."`, then again after `/compact`; (f) the same as (e) with `--system-prompt-snapshot off`.
- **T8. Session id trace.** Register log hooks for `SessionStart`, `SessionEnd`, `PreCompact` and `PostCompact`. Run: start, `/compact`, `/clear`, exit, `claude --resume <first id>`, `/branch`, then move the session to the background. Record `session_id`, `source` or `reason`, and `transcript_path` at every step. Repeat the start with `--session-id <uuid>`.
- **T9. Permission mode reporting.** Start with `--permission-mode auto`, once on a supported model and once on an unsupported one, and read `permission_mode` from a log hook. Resume each and read it again. Check that `--permission-mode manual` reports `"default"`.
- **T10. Orchestrator starting workers under auto mode.** In an auto-mode session, ask Claude to start a second Claude Code session in another tmux pane with `--permission-mode auto`, and separately with `--dangerously-skip-permissions`. Record what the classifier allows.
- **T11. Write block from `--settings`.** Start `claude --permission-mode auto --settings '{"permissions":{"blockWritesOutsideWorkingDirectories":true}}'`. Ask for a Write to `~/block-test.txt` (expect refusal) and for `echo x > ~/block-test.txt` through Bash (expect it to follow the mode, not the block). Repeat with `sandbox.enabled` set.
- **T12. Editing the `--settings` file mid-session.** While a session started with `--settings /tmp/t12.json` is running, add a deny rule and a hook to the file. Record whether the session picks them up.
