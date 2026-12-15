//! Finds the pane of a Codex session whose hooks run in the app-server daemon.
//!
//! Codex keeps one background `codex app-server` per `CODEX_HOME`, and every
//! TUI with that home runs its sessions there. The daemon also runs the hooks,
//! so they inherit `$TMUX_PANE` from whichever pane happened to start it: every
//! other pane stays unknown to the sidebar while its events pile up on the
//! wrong one. The payload names the session but not the TUI showing it, so the
//! pane is worked out from the TUIs running in tmux.

use std::path::Path;

use crate::event::AgentEvent;
use crate::process::{self, ProcessSnapshot};
use crate::tmux::{self, CODEX_AGENT, PaneLocation};

/// How long after its start a TUI may create its first session. It takes
/// about a second, more when it has to start the daemon.
const STARTUP_MS: u64 = 10_000;

/// A Codex TUI running in a tmux pane.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tui {
    pane: String,
    /// Session the pane last reported, empty before its first hook.
    session_id: String,
    argv: Vec<String>,
    /// Directory its sessions run in.
    dir: String,
    started_ms: Option<u64>,
}

/// The pane `event` belongs to, or `None` when no pane shows its session.
/// `env_pane` is right unless the daemon ran the hook.
pub(super) fn resolve_pane(
    event: &AgentEvent,
    session_id: &str,
    cwd: &str,
    env_pane: &str,
) -> Option<String> {
    let daemon = ProcessSnapshot::scan()
        .and_then(|processes| Some((daemon_above(&processes, std::process::id())?, processes)));
    let Some((daemon, processes)) = daemon else {
        return Some(env_pane.to_string()).filter(|pane| !pane.is_empty());
    };
    let home = codex_home(&process::read_invocation(daemon)?);
    let tuis: Vec<Tui> = tmux::query_pane_locations()
        .into_iter()
        .filter_map(|loc| tui_in(loc, &processes, &home))
        .collect();
    owner(&tuis, event, session_id, cwd, focused_panes).map(|tui| tui.pane.clone())
}

/// The daemon running process `pid`, if any. Only the nearest Codex counts: a
/// `codex exec` started by an agent's shell runs its own hooks.
fn daemon_above(processes: &ProcessSnapshot, pid: u32) -> Option<u32> {
    let (pid, info) = processes
        .ancestors(pid)
        .filter_map(|pid| Some((pid, processes.info_by_pid.get(&pid)?)))
        .find(|(_, info)| process::process_matches_agent(info, CODEX_AGENT))?;
    // Without `--listen` the server talks to one parent over stdio, such as
    // an editor extension, and has no TUI to find.
    let mut args = info.args.split_whitespace();
    (args.any(|arg| arg == "app-server") && args.any(|arg| arg.starts_with("--listen")))
        .then_some(pid)
}

fn tui_in(loc: PaneLocation, processes: &ProcessSnapshot, home: &str) -> Option<Tui> {
    let pid = processes.interactive_agent_pid(loc.pane_pid, CODEX_AGENT)?;
    let invocation = process::read_invocation(pid)?;
    if invocation.argv.iter().any(|arg| arg == "app-server") || codex_home(&invocation) != home {
        return None;
    }
    let cwd = process::process_cwd(pid).unwrap_or(loc.current_path);
    Some(Tui {
        pane: loc.pane_id,
        session_id: if loc.agent == CODEX_AGENT {
            loc.session_id
        } else {
            String::new()
        },
        dir: session_dir(&invocation.argv, &cwd),
        argv: invocation.argv,
        started_ms: process::started_ms(pid),
    })
}

/// The TUI that shows `session_id`.
fn owner<'a>(
    tuis: &'a [Tui],
    event: &AgentEvent,
    session_id: &str,
    cwd: &str,
    focused: impl FnOnce() -> Vec<String>,
) -> Option<&'a Tui> {
    if session_id.is_empty() {
        return None;
    }
    let recorded = tuis.iter().find(|tui| tui.session_id == session_id);
    // The daemon ends a session about a minute after its TUI left it, when
    // the pane may already show another one.
    if recorded.is_some() || matches!(event, AgentEvent::SessionEnd { .. }) {
        return recorded;
    }

    // A session keeps running in the daemon after its TUI quits or moves on.
    // Only the start of a turn may take over a pane that shows another one.
    let starts_turn = matches!(
        event,
        AgentEvent::SessionStart { .. } | AgentEvent::UserPromptSubmit { .. }
    );
    let candidates: Vec<&Tui> = tuis
        .iter()
        .filter(|tui| starts_turn || tui.session_id.is_empty())
        .collect();
    if let Some(resumed) = candidates
        .iter()
        .find(|tui| tui.argv.iter().any(|arg| arg == session_id))
    {
        return Some(resumed);
    }

    let here: Vec<&Tui> = candidates
        .into_iter()
        .filter(|tui| same_dir(&tui.dir, cwd))
        .collect();
    let unclaimed: Vec<&Tui> = here
        .iter()
        .copied()
        .filter(|tui| tui.session_id.is_empty())
        .collect();
    // A TUI creates its session while starting up, so a new session belongs
    // to the last one started just before it.
    let created = created_ms(session_id);
    let age_at_creation = |tui: &Tui| created?.checked_sub(tui.started_ms?);
    let creator = unclaimed
        .iter()
        .copied()
        .filter_map(|tui| Some((age_at_creation(tui)?, tui)))
        .min_by_key(|(age, _)| *age);
    if let Some((age, tui)) = creator
        && age <= STARTUP_MS
    {
        return Some(tui);
    }
    if !starts_turn {
        return None;
    }

    // `/new`, the resume picker, or a TUI held up by a sign-in: the user just
    // typed the prompt in the pane, so it has the focus.
    let pool = if unclaimed.is_empty() {
        &here
    } else {
        &unclaimed
    };
    if here.len() > 1 {
        let focused = focused();
        if let Some(tui) = here.iter().find(|tui| focused.contains(&tui.pane)) {
            return Some(tui);
        }
    }
    match pool[..] {
        [only] => Some(only),
        _ => creator.map(|(_, tui)| tui),
    }
}

/// The active pane of every attached client.
fn focused_panes() -> Vec<String> {
    tmux::run_tmux(&["list-clients", "-F", "#{pane_id}"])
        .map(|out| out.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// `CODEX_HOME` of a Codex process. Only Linux exposes it; elsewhere every
/// process reports the default, so all homes count as one.
fn codex_home(invocation: &process::Invocation) -> String {
    let home = invocation
        .env
        .iter()
        .find(|(key, _)| key == "CODEX_HOME")
        .map(|(_, value)| value.trim_end_matches('/').to_string());
    home.filter(|home| !home.is_empty())
        .unwrap_or_else(|| format!("{}/.codex", std::env::var("HOME").unwrap_or_default()))
}

/// Where a TUI started in `cwd` runs its sessions, honoring `--cd`.
fn session_dir(argv: &[String], cwd: &str) -> String {
    let flag = argv.iter().enumerate().find_map(|(i, arg)| {
        if arg == "-C" || arg == "--cd" {
            return argv.get(i + 1).map(String::as_str);
        }
        arg.strip_prefix("--cd=")
    });
    match flag {
        Some(dir) => Path::new(cwd).join(dir).to_string_lossy().into_owned(),
        None => cwd.to_string(),
    }
}

fn same_dir(a: &str, b: &str) -> bool {
    a == b
        || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// Creation time encoded in a session id (UUIDv7: 48 bits of epoch millis).
fn created_ms(session_id: &str) -> Option<u64> {
    let hex: String = session_id.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || hex.chars().nth(12) != Some('7') {
        return None;
    }
    u64::from_str_radix(hex.get(..12)?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Created 2026-12-15 08:03:46.900 and 08:03:55.750 UTC.
    const FIRST: &str = "01a278ba-a254-7790-aaeb-85a737a79743";
    const SECOND: &str = "01a278ba-c4e6-7d03-ae31-7c8a4aac18f8";
    const FIRST_MS: u64 = 0x01a2_78ba_a254;
    const SECOND_MS: u64 = 0x01a2_78ba_c4e6;

    fn tui(pane: &str, dir: &str, started_ms: u64) -> Tui {
        Tui {
            pane: pane.into(),
            session_id: String::new(),
            argv: vec!["codex".into()],
            dir: dir.into(),
            started_ms: Some(started_ms),
        }
    }

    fn showing(session_id: &str, tui: Tui) -> Tui {
        Tui {
            session_id: session_id.into(),
            ..tui
        }
    }

    fn event(name: &str) -> AgentEvent {
        use crate::event::EventAdapter;
        let input = serde_json::json!({"tool_name": "Bash"});
        super::super::CodexAdapter.parse(name, &input).unwrap()
    }

    fn pane_of(tuis: &[Tui], name: &str, session_id: &str, focused: &[&str]) -> Option<String> {
        owner(tuis, &event(name), session_id, "/repo", || {
            focused.iter().map(|pane| pane.to_string()).collect()
        })
        .map(|tui| tui.pane.clone())
    }

    #[test]
    fn daemon_is_found_above_the_hook() {
        let processes = ProcessSnapshot::from_ps_output(
            "1 0 systemd systemd\n\
             50 1 codex /h/releases/0.177.4/bin/codex app-server --listen unix:// --managed-daemon\n\
             60 50 bash bash /p/hook.sh codex stop\n\
             61 60 herdmux herdmux hook codex stop\n",
        );
        assert_eq!(daemon_above(&processes, 61), Some(50));
    }

    #[test]
    fn hooks_outside_the_daemon_keep_their_own_pane() {
        let processes = ProcessSnapshot::from_ps_output(
            "1 0 systemd systemd\n\
             40 1 codex codex --yolo\n\
             41 40 herdmux herdmux hook codex stop\n\
             50 1 codex codex app-server --listen unix://\n\
             51 50 codex codex exec review\n\
             52 51 herdmux herdmux hook codex stop\n\
             70 1 codex codex app-server\n\
             71 70 herdmux herdmux hook codex stop\n",
        );
        assert_eq!(daemon_above(&processes, 41), None, "embedded TUI");
        assert_eq!(daemon_above(&processes, 52), None, "nested codex exec");
        assert_eq!(daemon_above(&processes, 71), None, "stdio app-server");
    }

    #[test]
    fn new_session_goes_to_the_tui_in_its_directory() {
        let tuis = [tui("%1", "/other", FIRST_MS - 10), tui("%2", "/repo", 5)];
        let pane = pane_of(&tuis, "session-start", FIRST, &[]);
        assert_eq!(pane.as_deref(), Some("%2"));
    }

    #[test]
    fn tuis_sharing_a_directory_are_told_apart_by_start_time() {
        let tuis = [
            tui("%1", "/repo", FIRST_MS - 900),
            tui("%2", "/repo", SECOND_MS - 900),
        ];
        // In either order, and from any event: a pane can first be heard of
        // in the middle of a turn.
        for name in ["session-start", "activity-log", "stop"] {
            assert_eq!(pane_of(&tuis, name, SECOND, &[]).as_deref(), Some("%2"));
            assert_eq!(pane_of(&tuis, name, FIRST, &[]).as_deref(), Some("%1"));
        }
    }

    #[test]
    fn recorded_session_wins_over_everything_else() {
        let tuis = [
            tui("%1", "/repo", FIRST_MS - 900),
            showing(FIRST, tui("%2", "/elsewhere", SECOND_MS)),
        ];
        let pane = pane_of(&tuis, "activity-log", FIRST, &["%1"]);
        assert_eq!(pane.as_deref(), Some("%2"));
    }

    #[test]
    fn resumed_session_is_found_on_the_command_line() {
        let mut resumed = tui("%2", "/repo", SECOND_MS);
        resumed.argv = vec!["codex".into(), "resume".into(), FIRST.into()];
        let tuis = [tui("%1", "/repo", FIRST_MS - 900), resumed];
        let pane = pane_of(&tuis, "session-start", FIRST, &["%1"]);
        assert_eq!(pane.as_deref(), Some("%2"));
    }

    #[test]
    fn prompt_moves_the_only_tui_to_its_new_session() {
        let tuis = [showing(FIRST, tui("%1", "/repo", FIRST_MS - 900))];
        let pane = pane_of(&tuis, "user-prompt-submit", SECOND, &[]);
        assert_eq!(pane.as_deref(), Some("%1"));
    }

    #[test]
    fn prompt_in_a_new_session_goes_to_the_focused_tui() {
        let tuis = [
            showing("a", tui("%1", "/repo", 1)),
            showing("b", tui("%2", "/repo", 2)),
        ];
        let pane = |focused: &[&str]| pane_of(&tuis, "session-start", FIRST, focused);
        assert_eq!(pane(&["%1"]).as_deref(), Some("%1"));
        assert_eq!(pane(&["%9"]), None, "no guess between two busy panes");
    }

    #[test]
    fn idle_tui_does_not_take_a_session_created_long_after_it_started() {
        // `/new` in %1 while %2 was opened but never prompted.
        let tuis = [
            showing("a", tui("%1", "/repo", 1)),
            tui("%2", "/repo", FIRST_MS - STARTUP_MS - 1),
        ];
        let pane = |name, focused: &[&str]| pane_of(&tuis, name, FIRST, focused);
        assert_eq!(pane("session-start", &["%1"]).as_deref(), Some("%1"));
        assert_eq!(pane("session-start", &["%2"]).as_deref(), Some("%2"));
        assert_eq!(pane("activity-log", &["%2"]), None);
    }

    #[test]
    fn spawned_tui_gets_its_session_while_the_spawner_has_the_focus() {
        let tuis = [
            showing("a", tui("%1", "/repo", 1)),
            tui("%2", "/repo", FIRST_MS - 900),
        ];
        let pane = pane_of(&tuis, "session-start", FIRST, &["%1"]);
        assert_eq!(pane.as_deref(), Some("%2"));
    }

    #[test]
    fn background_session_does_not_take_over_a_pane() {
        // Its TUI moved on to another session, or quit and made room for a
        // TUI that started after the session was created.
        let moved_on = [showing(SECOND, tui("%1", "/repo", FIRST_MS - 900))];
        let replaced = [tui("%1", "/repo", SECOND_MS)];
        for tuis in [moved_on, replaced] {
            for name in ["activity-log", "stop", "notification", "interrupt"] {
                assert_eq!(pane_of(&tuis, name, FIRST, &["%1"]), None, "{name}");
            }
        }
    }

    #[test]
    fn late_session_end_only_clears_the_pane_still_showing_it() {
        let mut tui = tui("%1", "/repo", FIRST_MS - 900);
        tui.argv.push(FIRST.into());
        let moved_on = [showing(SECOND, tui.clone())];
        assert_eq!(pane_of(&moved_on, "session-end", FIRST, &["%1"]), None);
        let still = [showing(FIRST, tui)];
        let pane = pane_of(&still, "session-end", FIRST, &[]);
        assert_eq!(pane.as_deref(), Some("%1"));
    }

    #[test]
    fn missing_session_id_matches_nothing() {
        let tuis = [tui("%1", "/repo", 1)];
        assert_eq!(pane_of(&tuis, "session-start", "", &["%1"]), None);
    }

    #[test]
    fn codex_home_defaults_to_dot_codex() {
        let with = |env: &[(&str, &str)]| {
            codex_home(&process::Invocation {
                env: env
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
                ..Default::default()
            })
        };
        let default = with(&[]);
        assert!(default.ends_with("/.codex"));
        assert_eq!(with(&[("CODEX_HOME", "")]), default);
        assert_eq!(with(&[("CODEX_HOME", &format!("{default}/"))]), default);
        assert_eq!(with(&[("CODEX_HOME", "/work/.codex")]), "/work/.codex");
    }

    #[test]
    fn session_dir_honors_cd_flag() {
        let dir = |args: &str| {
            let argv: Vec<String> = args.split(' ').map(str::to_string).collect();
            session_dir(&argv, "/repo")
        };
        assert_eq!(dir("codex --yolo"), "/repo");
        assert_eq!(dir("codex -C /wt"), "/wt");
        assert_eq!(dir("codex --cd sub"), "/repo/sub");
        assert_eq!(dir("codex --cd=/wt"), "/wt");
    }

    #[test]
    fn created_ms_reads_uuid_v7_only() {
        assert_eq!(created_ms(FIRST), Some(FIRST_MS));
        assert_eq!(created_ms("8f14e45f-ceea-467f-a8a5-2f3c1d4e5b6a"), None);
        assert_eq!(created_ms("sess-codex-1"), None);
    }
}
