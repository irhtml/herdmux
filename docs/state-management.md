# State Management Architecture

## State Scope & Update Frequency

Every piece of state belongs to one of three scopes: **Global** (shared across all sidebar instances via tmux variables), **Per-pane** (keyed by tmux pane ID), or **Local** (single sidebar process only). The table below shows where each field lives, how often it updates, and what triggers the update.

### Global State (synced via tmux global variables)

Stored in `GlobalState`. Written to tmux on change, with the cursor save
debounced briefly so selection changes do not block redraw/input handling.
Reloaded by `AppState::refresh_tick`, before the tmux snapshot, once the
sidebar has been hidden for 2+ ticks (see [Refresh Cadence](#refresh-cadence)).

| Field | Tmux Variable | Update Trigger | Description |
|-------|--------------|----------------|-------------|
| `status_filter` | `@sidebar_filter` | User input (left/right key) | Active status filter (All/Inbox/Running/Background/Waiting/Idle/Error) |
| `selected_pane_row` | `@sidebar_cursor` | User input (j/k key); tmux write flushed after a short debounce | Cursor position in agent list |
| `repo_filter` | `@sidebar_repo_filter` | User input (repo popup) | Repository filter (All or specific repo) |
| `session_scope` | `@sidebar_session_scope` | User input (`s` key) | When on, each sidebar lists only the agents of its own tmux session. Ignored while the search is open |
| `view` | `@sidebar_view` | User input (`v` key) | `ViewMode`: `full` rows, or `compact` rows where only the cursor row (or the focused agent when the sidebar lacks the keyboard) shows details |
| `sort` | `@sidebar_sort` | User input (`o` key) | `SortMode`: `repo` groups, `recent` (one list), or `priority` (one list, the agents that need the user first, then by last activity). `repo` and `recent` order by last activity: repositories by their latest agent, agents newest first. Pinned agents lead either way |

Each field has a corresponding `last_saved_*` to prevent sync conflicts — only overwrites tmux if the local write succeeded.

### Per-pane State (keyed by pane ID)

Written by `cli/hook.rs` on agent events, read by `query_sessions()` every **1 second** while a client is viewing the sidebar's window. A hidden sidebar re-reads every 10 seconds instead (see [Refresh Cadence](#refresh-cadence)).

Each pane's runtime data is split into two buckets:

| Source | Update Trigger | Description |
|--------|----------------|-------------|
| tmux pane options | Event-driven + cleanup on agent exit | Agent type, status, cwd, permission mode, prompt, subagents, worktree, etc. |
| `PaneRuntimeState` in `AppState` | Refresh cycle + cleanup on agent exit | `ports`, `command`, `task_progress`, `task_dismissed_total`, `inactive_since` |

Pane options written to tmux:

| Tmux Option | Update Trigger | Description |
|-------------|----------------|-------------|
| `@pane_agent` | SessionStart | Agent type ("claude" / "codex" / "opencode") |
| `@pane_status` | Every event | Status ("running" / "background" / "waiting" / "idle" / "error") |
| `@pane_cwd` | SessionStart, CwdChanged | Working directory |
| `@pane_permission_mode` | SessionStart, hook event | Permission mode |
| `@pane_prompt` | UserPromptSubmit, Stop | Latest prompt or response text |
| `@pane_prompt_source` | UserPromptSubmit, Stop | "user" or "response" |
| `@pane_started_at` | UserPromptSubmit | Unix epoch when agent started |
| `@pane_prompt_at` | UserPromptSubmit | Epoch milliseconds of the latest submitted prompt. Kept across Stop so `agent prompt` can confirm a submit landed and `agent wait --since` can tell the current turn from an earlier one |
| `@pane_resume_pending` | `resume restore` (set), SessionStart (clear) | Epoch seconds when `resume restore` typed a resume command into the pane. While set (up to 30 min), `resume save` keeps the pane's previous entry instead of dropping it |
| `@pane_desc` | User (`tmux set -p @pane_desc`), `agent spawn --desc`, `resume restore` | Free-form pane tag. Never written by hooks and never cleared on agent exit; `agent` commands accept it as a target |
| `@pane_pinned` | Sidebar `p` key, `resume restore` | `1` when the user pinned the pane. Owned by the pane like `@pane_desc`: never written by hooks and never cleared on agent exit. Saved and restored by `resume` |
| `@pane_activity_at` | UserPromptSubmit, Stop, StopFailure, Interrupt, Notification (non-meta), SessionStart (except `resume`) | Epoch seconds of the last turn boundary. Drives the last-active age, stale dimming and the recent-first order. A resume does not stamp it, so a session relaunched after a reboot keeps the age its transcript shows. Cleared on agent exit |
| `@pane_unread` | Stop, StopFailure (set unless a client shows the window); typed UserPromptSubmit, SessionStart, `mark-read`, `agent read`, `agent prompt --wait` (clear) | `1` when the agent's turn ended while no attached client showed its window. Stop sets it, then checks visibility and unsets it, so a focus change racing the hook is never lost. Drives the inbox filter and the unread look of a row: the `◆` icon, a `▌` stripe down its left edge, a bold name and a bright reply preview. Cleared on agent exit |
| `@pane_notify_pid` | `herdmux notify-wait` (Linux) | Process id of the helper waiting for a click on the pane's latest desktop notification. The next notification for the pane stops that helper (after checking the id still belongs to one) and writes its own |
| `@pane_spawned_by` | `agent spawn` | Pane id of the pane that ran `agent spawn` to create this pane. Owned by the pane like `@pane_desc`: never cleared, since pane ids are not reused within a server, so it survives `/clear` and agent restarts. Not restored after a reboot. The sidebar shows it as a "spawned by" row using the parent's `@pane_desc` (its pane id when the parent is untagged or closed); `agent list` shows the raw id |
| `@pane_attention` | SessionStart, Stop, StopFailure, Interrupt (clear); Notification, PermissionDenied, TeammateIdle (set) | "notification" or "clear" |
| `@pane_wait_reason` | StopFailure, PermissionDenied, TeammateIdle | Reason for waiting/error (`permission_denied`, `teammate_idle:<name>`, or error text) |
| `@pane_bg_cmd` | ActivityLog (bg Bash), Refresh sweep (clear), SessionEnd (clear) | Latest sanitized command of a Bash tool started with `run_in_background`. Its presence is the single source of truth for "live bg shell" — Stop routes to `background` while it is set, and the row body renders the command. Persists across UserPromptSubmit so shells spanning turns stay visible; overwritten by the next bg Bash. The refresh loop runs a `ps`-based liveness sweep each tick and clears the marker (plus downgrades `background → idle`) when no process matches the stored command. Only the most recent bg Bash is tracked; older ones are not retained. |
| `@pane_subagents` | SubagentStart/Stop | Comma-separated active subagent list |
| `@pane_worktree_name` | SessionStart | Worktree name (if applicable) |
| `@pane_worktree_branch` | SessionStart | Worktree branch (if applicable) |
| `@pane_session_id` | SessionStart, UserPromptSubmit, Notification, Stop, StopFailure, Interrupt, PermissionDenied, CwdChanged | Agent-reported session id (skipped when subagents are active) |

In-memory per-pane runtime state. Every field lives inside
`PaneRuntimeState` so the whole record is dropped together when its
pane disappears (`prune_pane_states_to_current_panes`).

| Field | Update Frequency | Description |
|-------|-----------------|-------------|
| `pane_states.map[...].ports` | Every 10s (port scan) | Listening localhost ports detected from the pane process tree |
| `pane_states.map[...].command` | Every 10s (port scan) | Best-effort commandline for the pane process tree, with tmux command fallback in the UI |
| `pane_states.map[...].task_progress` | Every 1s (refresh cycle) | Parsed from activity log — task list per pane |
| `pane_states.map[...].task_dismissed_total` | On task completion | Tracks dismissed completed-task counts |
| `pane_states.map[...].inactive_since` | On status change | Debounce timestamp (3s grace before hiding tasks) |
| `pane_states.map[...].tab_pref` | On user tab switch | Remembered bottom tab choice per pane (cleared on relaunch) |
| `pane_states.map[...].task_progress_log_mtime` | Every 1s (refresh cycle) | mtime of the task-progress log last parsed; skips re-parsing when unchanged |

Per-pane file-based state:

| File | Update Trigger | Read Frequency | Description |
|------|---------------|----------------|-------------|
| `/tmp/tmux-agent-activity_{pane_id}.log` | Each ActivityLog event | Every 1s | Tool usage log (`HH:MM\|tool\|label`), max 200 lines |
| `/tmp/tmux-agent-response_{pane_id}.json` | Stop, Interrupt (empty `message`); written before the status flips to idle | On `agent read` / `agent prompt --wait` | Full last assistant message as `{session_id, prompt_at_ms, stopped_at_ms, message}`, mode 0600, replaced atomically. Removed by both teardown paths. `agent read` refuses it when its `session_id` differs from the pane's current one |

### Resume State (per tmux server)

Written by `resume save` (run from tmux-resurrect's `post-save-layout` hook when `@sidebar_resume` is `on`) and read by `resume restore` (run from `post-restore-all`).

| File | Description |
|------|-------------|
| `${XDG_STATE_HOME:-~/.local/state}/herdmux/resume-{socket}.json` | Mode 0600, one file per tmux socket name. Holds `socket_path`, `saved_at`, `restored_at`, one entry per interactive agent pane (location as session / window index / pane index, window pane count, process cwd, agent, session id, normalized argv, allowlisted env, `had_turn`, `transcript_found`) and every pane's `@pane_desc` tag and `@pane_pinned` flag, because tmux-resurrect does not save pane options |
| `${XDG_STATE_HOME:-~/.local/state}/herdmux/restore.log` | One block per restore (the command typed into each pane, or why it was skipped) plus failures of hook-mode (`--quiet`) saves. Truncated past 256 KiB |

### Parked Sessions

Written by `herdmux park` (the sidebar's `z` key) and read by the search and the agent finder, which load them when the search opens. `park resume` deletes a record once the resumed agent reports `@pane_session_id`; `park forget` (`Ctrl+d` in the search) deletes it unasked.

| File | Description |
|------|-------------|
| `${XDG_STATE_HOME:-~/.local/state}/herdmux/parked/{session_id}.json` | Mode 0600, one file per session, so parks running at the same time never lose each other's records; parking a session again replaces it. Holds `version`, the resume fields (cwd, agent, session id, normalized argv, allowlisted env), `parked_at`, the tmux session and window name, `@pane_desc`, `@pane_pinned`, Claude's title, goal and last typed prompt, repository and branch, and the handoff with `handoff_from_agent` (false when it is the last reply) |

Only `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `XDG_DATA_HOME` are ever read from an agent's environment (`process::ENV_ALLOWLIST`), and the list is re-applied when the file is loaded. An agent counts as interactive only when it is the pane's root process, a direct child of the pane shell, or the child of a `node`/`bun` launcher named after it; agents nested deeper (a script running `claude -p`) are never saved.

`resume restore` acts only within 10 minutes of the tmux server's start and on the same socket (unless `--force`), and only types into a pane that is a shell with no `@pane_agent`, sits at the saved location, has the saved window pane count, and is in the saved directory. A save during that window does not replace a snapshot taken before the server started until a restore has run (`restored_at`).

### Merge Request Cache (shared by all sidebars)

| File | Update Trigger | Read Frequency | Description |
|------|---------------|----------------|-------------|
| `${XDG_CACHE_HOME:-~/.cache}/herdmux/merge-requests.json` | After an MR pass fetched stale branches | Each MR pass (MRs tab on screen) | Mode 0600, replaced atomically. Maps `origin` URL → branch → `{fetched_at, mrs: [{number, title, url, draft}]}`. An entry is fresh for `MR_CACHE_TTL_SECS` (300s); entries older than 7 days are pruned on write. A failed lookup leaves the old entry and its timestamp untouched. The file is re-read before each write, so concurrent sidebars lose at most one fetch to the race |

### Local State (single sidebar process only)

"Every 1s" below means every refresh tick while the sidebar's window is visible; a hidden sidebar re-syncs every 10s (see [Refresh Cadence](#refresh-cadence)).

| Field | Update Frequency | Description |
|-------|-----------------|-------------|
| `repo_groups` | Every 1s | Panes grouped by git repo root (built directly from `tmux::query_sessions()` output, not stored separately as a session list) |
| `focus_state.focused_pane_id` | Every 1s, plus immediately on user-initiated pane jumps | Currently focused agent pane |
| `focus_state.sidebar_focused` | Every 1s | Whether sidebar pane itself has focus |
| `focus_state.focus` | On user input | UI focus: `Filter` / `Panes` / `ActivityLog`; input also triggers an immediate redraw so focus changes appear without waiting for the next poll tick |
| `focus_state.prev_focused_pane_id` | Every 1s | Previous focused pane ID (for detecting focus changes) |
| `now` | Every 1s | Current Unix epoch |
| `scrolls.panes` | On user input / render | Agent list scroll position |
| `scrolls.git` | On user input / render | Git status scroll position |
| `scrolls.merge_requests` | On user input / render | MRs tab scroll position |
| `activity.scroll` | On user input / render | Activity log scroll position |
| `activity.entries` | Every 1s | Focused pane's activity entries (max 50) |
| `activity.max_entries` | Once at startup | Max activity log entries to display |
| `activity.log_cache` | Every 1s | `(focused_pane_id, mtime)` of the last-rendered activity log; skips re-reads when unchanged |
| `git` | On focus change / every 2s while visible (bg thread) | Branch, diff stats, ahead/behind, PR number. Focus requests wake the worker immediately; generation tags reject stale results. Local status arrives before PR lookups. |
| `merge_requests` | On MR pass (bg thread) | `MergeRequestsState`: open MRs for every branch checked out in the sidebar's tmux session, plus `pending` while lookups run. The MR thread polls only while the MRs tab is on screen: immediately when it comes into view, then every 60s. Each pass runs one `list-panes -s` and two git calls per unique pane path, publishes the cached results, then calls `glab mr list` (GitLab) or `gh pr list` (GitHub) for stale branches only, at most 6 at a time |
| `pending_open_url` | On MR row click / main loop | URL queued by a click; the main loop hands it to `xdg-open` (`open` on macOS), so input handlers never spawn processes |
| `spawn_job` | On spawn confirmation / worker completion | One background checkout + split job, saved input for retry, and persistent progress banner. The input loop polls completion without blocking. |
| `bottom_tab` | On user input / auto-switch | Current bottom panel tab |
| `theme` | Once at startup | Color theme from tmux `@sidebar_color_*` variables |
| `popup` | On user input / render | `PopupState` enum: `None` / `Repo { selected, area }` / `Notices { area }`. Enforces "at most one popup open" via the type system |
| `layout` | Every frame (render) | `FrameLayout` sub-struct bundling the ephemeral fields the UI rewrites every frame for click hit-testing: `pane_row_targets`, `line_to_row`, `repo_button_col`, `repo_spawn_targets`, `spawn_remove_targets`, `hyperlink_overlays`, `merge_request_targets`, `bottom_tab_targets` |
| `notices` | Once at startup / on copy | `NoticesState` sub-struct: `button_col`, `missing_hook_groups`, `claude_plugin_status`, `claude_settings_has_residual_hooks`, `claude_plugin_notice`, `copy_targets`, `copied_at` |
| `timers` | Refresh cycle / on user input | `RefreshTimers` sub-struct gating periodic work: `last_filter_click` (debounce), `last_port_refresh`, `port_scan_initialized`, `port_scan_in_flight` |
| `pending_osc52_copy` | On successful copy / frame flush | OSC 52 clipboard payload queued for terminal forwarding |
| `pet_state` | Every 200ms (animation) | `Idle` / `WalkRight` / `Working` / `WalkLeft` |
| `pet_x` | Every 200ms (animation) | Pet X position |
| `pet_frame` | Every 200ms (animation) | Animation frame counter |
| `pet_bob_timer` | Every 200ms (animation) | Idle bob motion timer |
| `pet_enabled` | Once at startup | Whether the pet is drawn and ticked (from `@sidebar_pet`) |
| `spinner_frame` | Every 200ms (animation) | Spinner animation frame counter |
| `icons` | Once at startup | `StatusIcons` theme (overridable via tmux options) |
| `tmux_pane` | Once at startup | This sidebar's own tmux pane ID |
| `pane_states.seen` | Every 1s | Set of pane IDs that have been seen as agents (bundled with `pane_states.map` under the `PaneRuntimeMap` wrapper) |
| `version_notice` | Once at startup (bg fetch) | GitHub release update notice, `None` when up-to-date |
| `sessions.names` | Every 10s (background thread) | `session_id → session name` map; scanned by `session_poll_loop` in `app/workers.rs` so the TUI thread never blocks on filesystem I/O. Put back on each pane (`session_name`) after every snapshot, since the snapshot rebuilds the panes |
| `digests` | Every 3s while visible (transcript thread) | `session_id → SessionDigest` for Claude panes: AI title, typed prompts (first one is the goal, capped at 400), newest message timestamp. Read by `TranscriptIndex` in `transcript.rs`, which tails `projects/*/<session id>.jsonl` in `$CLAUDE_CONFIG_DIR`, `~/.claude` and `~/.claude-*`, reading only bytes appended since the last poll. The event loop sends the thread the Claude session list whenever a snapshot changes it (`snapshot_gen`) |
| `search` | On user input / each `rebuild_row_targets` | `SearchState`: `open`, `query`, its own cursor (`selected`, so searching never moves the shared `@sidebar_cursor`), `hits` ranked by `search::score` then last activity, and `return_to` (the agent under the shared cursor when the search opened, restored on `Esc`). Both cursors follow their agent when rows reorder; a query edit moves the search cursor to the best match. While open, snapshots skip the session scope |
| `stale_after_secs` | Once at startup | From `@sidebar_stale_hours` (default 4h, `0` = off) |
| `mode` | Once at startup | `AppMode::Sidebar`, or `AppMode::Picker` for `herdmux pick` (search always open, no bottom panel, `Esc` or a jump sets `quit`) |
| `snapshot_gen` | Every tmux snapshot | Bumped when `repo_groups` is rebuilt; the event loop uses it to resend the transcript session list only when needed |

---

## Update Cycle Summary

```
┌─────────────────────────────────────────────────────────────┐
│  Every frame (~200ms)                                       │
│  layout.* (rebuilt by ui::draw), spinner + pet animation     │
├─────────────────────────────────────────────────────────────┤
│  Every 1s (refresh cycle) while a client views the window;  │
│  every 10s while hidden (see Refresh Cadence)               │
│  repo_groups, focus_state.focused_pane_id,                  │
│  layout.pane_row_targets, activity.entries,                 │
│  pane_states.map[..].task_progress                          │
├─────────────────────────────────────────────────────────────┤
│  Every 10s (port scan, visible window only)                 │
│  pane_states.map[..].ports, agent liveness cleanup          │
├─────────────────────────────────────────────────────────────┤
│  Every 10s (session_names background thread)                │
│  sessions.names map populated by session_poll_loop          │
├─────────────────────────────────────────────────────────────┤
│  Once at startup                                             │
│  theme, bottom_panel_height, notices.claude_plugin_*,       │
│  notices.claude_settings_has_residual_hooks,                │
│  notices.claude_plugin_notice, notices.missing_hook_groups  │
├─────────────────────────────────────────────────────────────┤
│  Every 3s while visible (transcript thread)                 │
│  digests (title, prompts, last message time per session)    │
├─────────────────────────────────────────────────────────────┤
│  Every 2s (git background thread)                           │
│  git (branch, diff, ahead/behind, PR)                       │
├─────────────────────────────────────────────────────────────┤
│  Every 60s while the MRs tab is on screen (MR thread)       │
│  merge_requests (glab / gh only for stale cache entries)    │
├─────────────────────────────────────────────────────────────┤
│  On a snapshot after 2+ hidden ticks (hidden: every 10s;    │
│  viewed again: at once)                                     │
│  GlobalState reloaded from tmux variables                   │
├─────────────────────────────────────────────────────────────┤
│  Event-driven (agent hooks)                                 │
│  @pane_* tmux options, activity log files                   │
├─────────────────────────────────────────────────────────────┤
│  On user input                                              │
│  focus_state.focus, scrolls.*, activity.scroll, bottom_tab, │
│  GlobalState fields, popup (PopupState enum),               │
│  timers.last_filter_click,                                  │
│  immediate selection / active-pane redraw                   │
├─────────────────────────────────────────────────────────────┤
│  Every frame (render)                                       │
│  layout.line_to_row, popup.area (Repo/Notices variants),    │
│  notices.button_col, notices.copy_targets,                  │
│  layout.hyperlink_overlays, layout.merge_request_targets,   │
│  layout.bottom_tab_targets                                  │
└─────────────────────────────────────────────────────────────┘
```

---

## Refresh Cadence

`toggle-all` leaves one sidebar per tmux window, but only the windows a client is viewing render anything anyone sees. With dozens of windows open, the per-second `list-panes -a` from hidden instances was most of the tmux server's CPU.

Each 1s tick in `app::run` therefore starts with a cheap probe of the sidebar's own pane (`tmux::get_sidebar_pane_info`, one `display-message` that also reads `window_active_clients`) and runs the full tmux snapshot (`AppState::refresh_tick`) only when one of these holds:

- a client is viewing the window (`SidebarPaneInfo::visible`),
- SIGUSR1 arrived from `tmux::notify_sidebars`, which signals the sidebars on screen. `mark-read` calls it on every focus change (the `window-pane-changed`, `session-window-changed`, `client-session-changed` and `client-attached` hooks), and `herdmux hook` calls it after an event that changes a row. Signal refreshes are spaced `SIGNAL_REFRESH_SPACING` (100ms) apart, or
- the sidebar is hidden and `HIDDEN_SYNC_INTERVAL` (10s) has elapsed since its last snapshot.

While hidden, a tick that does run the snapshot still does not ask for a port scan (`lsof` plus a `ps` snapshot; ports and per-pane commands are display-only, and the scan's own 10s gate is due by the first visible tick). The scan itself runs on the port thread (`process_scan_loop` in `app/workers.rs`), so a tick never waits for it. The event loop also skips spinner-driven redraws (every pty write is another parse for the tmux server) and clears the git polling thread's active flag. A hidden sidebar is back on the 1s cadence within one probe of a client viewing it; the select-window hook makes that instant.

A snapshot of a sidebar that has gone 2+ ticks without a viewer first reloads `GlobalState` from the tmux variables, because another instance may have changed the shared filters meanwhile. The reload comes before the snapshot since `session_scope` decides which sessions the snapshot keeps. It also runs on the hidden 10s snapshots, not only when the window is viewed again: tmux shows a pane's last frame the moment its window is selected, so a hidden sidebar that kept a stale filter would flash the wrong agent list until its first refresh finished. A single hidden tick does not trigger the reload, so a one-tick flicker of the probe cannot overwrite what the user just set.

`SidebarPaneInfo::visible` falls back to `window_active` on tmux older than 3.1, which lacks `window_active_clients`, and to `true` when the probe cannot be parsed, so an unexpected tmux reply never slows down a sidebar someone is looking at.

## Data Flow

```
Agent hooks (hook.sh)
  → CLI `hook` subcommand (cli/hook.rs)
    → resolve_adapter() (event.rs) → adapter.parse() → AgentEvent
    → adapter.pane() → the pane the event belongs to ($TMUX_PANE, see below)
    → handle_event() writes @pane_* tmux options + /tmp activity log files
                        ↓
TUI main loop (app::run in app.rs; submodules app/{setup,workers,input,render})
  → startup plugin-state reads (cli/plugin_state.rs)
    → installed_plugins.json / ~/.claude/settings.json
    → initializes Claude notices state once
                        ↓
  → refresh() every 1s
    → query_sessions() (tmux.rs)     ← reads @pane_* via `tmux list-panes -a`
    → group_panes_by_repo_cached() (group.rs) ← git info per path, reused for 3s
    → rebuild_row_targets()          ← list_items(): pins, repo/recent/priority order,
                                        GlobalState filters, or search hits
    → refresh_activity_data()        ← reads /tmp activity logs
    → refresh_task_progress()        ← updates PaneRuntimeState.task_progress
    → queue_port_scan_if_due()       ← every 10s while visible: asks the port thread
                                        for a `ps` + `lsof` scan
                        ↓
  → port_rx.try_recv()               ← apply_port_scan(): PaneRuntimeState.ports /
                                        command; clears the tmux metadata of panes
                                        whose agent is gone, then re-syncs
                        ↓
  → git_rx.try_recv()                ← receives GitData from background thread
  → digest_rx.try_recv()             ← receives transcript digests (Claude)
  → notices popup render/copy state  ← derived from AppState plugin fields
                        ↓
  → ui::draw() renders frame         ← reads all AppState fields
```

### Which pane an event belongs to

A hook inherits `$TMUX_PANE` from the agent that runs it, which is the agent's own pane for Claude Code and OpenCode. Codex runs its sessions, and their hooks, in one background `codex app-server` daemon per `CODEX_HOME`, so there `$TMUX_PANE` names the pane that happened to start the daemon. When a hook has such a daemon above it, `adapter/codex/daemon.rs` looks for the session among the Codex TUIs that run in tmux with the same `CODEX_HOME`, in this order:

1. The pane whose `@pane_session_id` is the session.
2. The TUI with the session id on its command line (`codex resume <id>`).
3. In the session's directory, the TUI without a session yet that started at most 10 seconds before the session was created. Session ids are UUIDv7, so they carry their creation time.
4. At the start of a turn only: the focused pane in that directory (`/new`, the resume picker), or the only one there.

An event that matches no pane is dropped. The daemon keeps sessions running after their TUI quit or moved on, and those must not write to a pane that shows something else. For the same reason `SessionEnd` only uses rule 1.

Two TUIs started within about a second of each other in the same directory can be mistaken for one another by rule 3.

### Unread mark

`@pane_unread` lives outside the TUI loop, since most windows have no sidebar. Stop and StopFailure set it, then unset it when `tmux::pane_on_screen` sees an attached client showing the pane's window (`window_active_clients > 0`; a zoomed window shows only its active pane). `agent-sidebar.conf` hooks `window-pane-changed`, `session-window-changed`, `client-session-changed` and `client-attached` to run `herdmux mark-read <window_id>`, which re-checks visibility when it runs and clears every pane the window shows (`tmux/visibility.rs`). `tmux::show_pane` selects the pane and window before it switches the client, in one tmux call, so a jump does not clear the window the target session showed before. The sidebar only reads the mark, through `PaneInfo::unread`.

---

## Key Types

```rust
enum Focus { Filter, Panes, ActivityLog }
enum ViewMode { Full, Compact }
enum SortMode { Repo, Recent }
enum AppMode { Sidebar, Picker }
enum StatusFilter { All, Running, Background, Waiting, Idle, Error }
enum RepoFilter { All, Repo(String) }
enum BottomTab { Activity, GitStatus }
enum PaneStatus { Running, Background, Waiting, Idle, Error, Unknown }
enum AgentType { Claude, Codex, OpenCode, Unknown }
enum PermissionMode { Default, Plan, AcceptEdits, Auto, DontAsk, BypassPermissions, Defer }

/// At-most-one popup state. The enum encodes both which popup is open
/// and its per-popup data so the invariant is checked by the type system.
enum PopupState {
    None,
    Repo { selected: usize, area: Option<Rect> },
    Notices { area: Option<Rect> },
    /// Modal text input shown when the user spawns a new worktree.
    SpawnInput {
        input: String,
        target_repo: String,
        target_repo_root: String,
        agent_idx: usize,
        mode_idx: usize,
        field: SpawnField,
        anchor_y: Option<u16>,
        error: Option<String>,
        area: Option<Rect>,
    },
    /// Confirmation prompt shown when the user removes a sidebar-spawned pane.
    RemoveConfirm {
        pane_id: String,
        branch: String,
        error: Option<String>,
        area: Option<Rect>,
    },
}

struct ScrollState {
    offset: usize,
    total_lines: usize,
    visible_height: usize,
}

struct HyperlinkOverlay {
    x: u16,
    y: u16,
    text: String,
    url: String,
}

struct PaneRuntimeState {
    ports: Vec<u16>,
    command: Option<String>,
    task_progress: Option<TaskProgress>,
    task_dismissed_total: Option<usize>,
    inactive_since: Option<u64>,
    tab_pref: Option<BottomTab>,
    task_progress_log_mtime: Option<SystemTime>,
}

/// Wraps `PaneRuntimeState` per pane plus the set of pane IDs that
/// have been seen as agents. Methods delegate to the underlying
/// `HashMap`; `seen` is read/written alongside `map` during refresh.
struct PaneRuntimeMap {
    map: HashMap<String, PaneRuntimeState>,
    seen: HashSet<String>,
}

/// Focus-related fields grouped so UI code can pass them as a single
/// sub-struct rather than juggling four flat fields.
struct FocusState {
    sidebar_focused: bool,
    focus: Focus,
    focused_pane_id: Option<String>,
    prev_focused_pane_id: Option<String>,
}

/// Non-activity scrolls (the agent list and the git bottom panel).
/// Activity's scroll lives inside `ActivityState` because it pairs
/// with the activity entries buffer.
struct ScrollStates {
    panes: ScrollState,
    git: ScrollState,
}

/// Activity-log snapshot for the focused pane plus cache metadata so
/// the polling tick can skip redundant file reads.
struct ActivityState {
    entries: Vec<ActivityEntry>,
    scroll: ScrollState,
    max_entries: usize,
    log_cache: Option<(String, SystemTime)>,
}

/// Session-name map scanned by a background thread so the TUI thread
/// never blocks on `~/.claude/sessions/*.json` reads.
struct SessionNamesState {
    names: HashMap<String, String>,
}

/// Frame-scoped render output cached for click hit-testing. Rewritten
/// every frame by the UI layer; consumed by mouse/keyboard handlers
/// before the next render.
struct FrameLayout {
    pane_row_targets: Vec<RowTarget>,
    line_to_row: Vec<Option<usize>>,
    repo_button_col: Option<u16>,
    repo_spawn_targets: Vec<RepoSpawnTarget>,
    spawn_remove_targets: Vec<SpawnRemoveTarget>,
    hyperlink_overlays: Vec<HyperlinkOverlay>,
}

/// Periodic-refresh bookkeeping. session_names refresh is intentionally
/// NOT here — it lives in a dedicated background thread so the TUI
/// thread never performs blocking filesystem I/O.
struct RefreshTimers {
    last_filter_click: Instant,
    last_port_refresh: Instant,
    port_scan_initialized: bool,
    port_scan_in_flight: bool,
}

/// All fields for the ⓘ notices button and its popup.
struct NoticesState {
    button_col: Option<u16>,
    missing_hook_groups: Vec<NoticesMissingHookGroup>,
    claude_plugin_status: ClaudePluginStatus,
    claude_settings_has_residual_hooks: bool,
    claude_plugin_notice: Option<ClaudePluginNotice>,
    copy_targets: Vec<NoticesCopyTarget>,
    copied_at: Option<(String, Instant)>,
}
```

---

## State Invariants

1. `selected_pane_row` is always < `layout.pane_row_targets.len()` — clamped in `rebuild_row_targets()`
2. `activity.entries` contains only the focused pane's entries — cleared on focus change
3. Tab preferences persist per pane in `PaneRuntimeState.tab_pref` and are restored on focus change. They vanish together with the rest of `PaneRuntimeState` when the pane is pruned, so a relaunched agent starts on the default tab
4. Git fetching respects the `git_tab_active` flag — stops when tab is hidden
5. Task progress has a 3-second debounce — prevents flicker when agent briefly pauses
6. Global state syncs via tmux variables — enables coordination across sidebar instances
7. Scroll positions are independent per panel — agents, activity, git each have their own `ScrollState`
8. `layout.line_to_row` is rebuilt every frame — ensures accurate click routing
9. Pane runtime state is pruned when the pane disappears — prevents stale per-pane ports, task progress, and tab preferences from surviving after the agent is gone
10. At most one popup is open at a time — enforced structurally by the `PopupState` enum, not by parallel boolean flags
11. Hook-based cleanup wins when available; pid-based cleanup is a slower fallback that removes panes when the agent process is gone but the hook did not fire
12. `@pane_prompt_at` only ever increases within a session, and the response file is written before `@pane_status` leaves `running`, so a waiter that sees the turn end always finds its reply
