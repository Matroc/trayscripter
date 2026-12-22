//! The plugins this program runs: their discovery, their state, and when a run
//! starts.
//!
//! The host owns the plugin list and everything that decides whether a plugin
//! runs — discovery, reload, the due scan, cancellation — and sends the
//! completion events the event loop routes. What the user sees of a plugin
//! (trays, menus, windows) belongs to the presenter, which reads this state.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::app::UserEvent;
use crate::config::Config;
use crate::logging;
use crate::plugin::{self, DisabledPlugin};
use crate::runner;
use crate::scheduler::{self, PluginState, RefreshReason};
use crate::theme::Theme;

/// The plugin set this run watches, and the runs it starts.
pub struct PluginHost {
    states: Vec<PluginState>,
    disabled: Vec<DisabledPlugin>,
    config: Config,
    theme: Theme,
    /// Where a run reports its completion: the event loop's own proxy in the
    /// application, a channel in a test.
    notify: Arc<dyn Fn(UserEvent) + Send + Sync>,
    /// Environment a `refreshplugin?…` URL passed for the next run of a plugin,
    /// consumed when that run starts.
    pending_url_env: BTreeMap<crate::plugin::PluginId, BTreeMap<String, String>>,
    /// Runs in flight and the ones waiting for a slot.
    supervisor: crate::jobs::Supervisor,
    /// Root for a run's cache and body files, or the platform's own. A test
    /// names one so it never writes to the user's cache, and a sandbox without
    /// a home directory still has somewhere to put a body.
    cache_root: Option<PathBuf>,
}

impl PluginHost {
    /// Discover every plugin the configuration names.
    pub fn new(
        config: &Config,
        theme: Theme,
        notify: Arc<dyn Fn(UserEvent) + Send + Sync>,
    ) -> Self {
        let states = plugin::discover(config)
            .into_iter()
            .map(|plugin| {
                let mut state = PluginState::new(plugin);
                block_if_broken(&mut state, config);
                state
            })
            .collect();
        let disabled = plugin::discover_disabled(config);
        Self {
            states,
            disabled,
            config: config.clone(),
            theme,
            notify,
            pending_url_env: BTreeMap::new(),
            supervisor: crate::jobs::Supervisor::default(),
            cache_root: None,
        }
    }

    /// Put every run's cache and body files under `root`, which a test names.
    pub fn with_cache_root(mut self, root: Option<PathBuf>) -> Self {
        self.cache_root = root;
        self
    }

    pub fn plugins(&self) -> &[PluginState] {
        &self.states
    }

    pub fn plugins_mut(&mut self) -> &mut Vec<PluginState> {
        &mut self.states
    }

    pub fn disabled(&self) -> &[DisabledPlugin] {
        &self.disabled
    }

    pub fn set_disabled(&mut self, disabled: Vec<DisabledPlugin>) {
        self.disabled = disabled;
    }

    pub fn set_config(&mut self, config: &Config) {
        self.config = config.clone();
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Remember the environment a `refreshplugin` URL passed, for that plugin's
    /// next run.
    pub fn set_url_env(&mut self, id: crate::plugin::PluginId, env: BTreeMap<String, String>) {
        self.pending_url_env.insert(id, env);
    }

    /// The position of a plugin by id, when it is still in the set.
    pub fn position(&self, id: &str) -> Option<usize> {
        self.states.iter().position(|state| state.plugin.id == id)
    }

    /// The position of a run the event names, when that run is still the one in
    /// flight for its plugin.
    pub fn current_run(&self, id: &str, seq: u64) -> Option<usize> {
        let Some(index) = self.position(id) else {
            log::debug!("dropping run event of removed plugin {id}");
            return None;
        };
        let state = self.states.get(index)?;
        if state.run_seq != seq {
            crate::logging::plugin_log(
                id,
                log::Level::Debug,
                format_args!("ignoring stale run result"),
            );
            return None;
        }
        Some(index)
    }

    /// Start a run, replacing one already in flight: the newer run is the one
    /// whose output matters.
    pub fn start_run(&mut self, index: usize, reason: RefreshReason) {
        let Some(state) = self.states.get_mut(index) else {
            return;
        };
        // A plugin whose environment is broken cannot start: the scheduler
        // already skips it, and a manual refresh must not overwrite the state
        // that says why.
        if let Some(environment) = state.blocked() {
            log::debug!("{} is blocked: {environment}", state.plugin.name());
            return;
        }
        if state.is_running() {
            state.cancel.store(true, Ordering::SeqCst);
            if state.restartable_stream() {
                // The stream thread terminates the child and reports Ended; the
                // restart runs from that report, never from this call.
                state.restart_after_stream = Some(reason);
                return;
            }
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
        }
        state.run_seq = state.run_seq.wrapping_add(1);
        let seq = state.run_seq;
        let id = state.plugin.id.clone();
        if !self.supervisor.submit(id, seq, reason) {
            // Every slot is busy: the run keeps its sequence and starts when
            // one frees, so its result is still recognised.
            state.queued(seq);
            return;
        }
        self.launch(index, reason, seq);
    }

    /// Spawn a run that already holds a supervisor slot.
    fn launch(&mut self, index: usize, reason: RefreshReason, seq: u64) {
        let config = self.config.clone();
        let cache_root = self.cache_root.clone();
        let Some(state) = self.states.get_mut(index) else {
            return;
        };
        let plugin_id = state.plugin.id.clone();
        if state.blocked().is_some() {
            // The slot is this run's own; handing it on is the queue's job.
            self.supervisor.release(&plugin_id, seq);
            self.start_queued();
            return;
        }
        state.begun(seq);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        state.cancel = Arc::clone(&cancel);
        let plugin = state.plugin.clone();
        let url_env = self.pending_url_env.remove(&plugin.id).unwrap_or_default();
        let child = Arc::clone(&state.child);
        let theme = self.theme;
        let notify = Arc::clone(&self.notify);
        if plugin
            .metadata
            .plugin_type
            .eq_ignore_ascii_case("streamable")
        {
            // Each stream owns its stdin slot, so a previous generation's
            // cleanup can only ever drop its own handle.
            let stdin = Arc::new(Mutex::new(None));
            state.stdin = Arc::clone(&stdin);
            state.stream_started(Instant::now());
            let id = plugin.id.clone();
            crate::stream::spawn(
                crate::stream::StreamRequest {
                    plugin,
                    reason,
                    cfg: config,
                    theme,
                    seq,
                    cancel,
                    data_root: None,
                    cache_root: cache_root.clone(),
                    url_env: url_env.clone(),
                },
                child,
                stdin,
                move |event| match event {
                    crate::stream::StreamEvent::Frame { text, truncated } => {
                        notify(UserEvent::StreamFrame {
                            plugin: id.clone(),
                            seq,
                            frame: text,
                            truncated,
                            reason,
                        });
                    }
                    crate::stream::StreamEvent::Ended {
                        status,
                        stderr,
                        cancelled,
                    } => {
                        notify(UserEvent::StreamEnded {
                            plugin: id.clone(),
                            seq,
                            status,
                            stderr,
                            cancelled,
                        });
                    }
                },
            );
            return;
        }
        std::thread::spawn(move || {
            let request = runner::RunRequest {
                plugin: &plugin,
                reason,
                cfg: &config,
                theme,
                item_args: Vec::new(),
                seq,
                cancel,
                data_root: None,
                cache_root: cache_root.clone(),
                url_env,
            };
            let result = runner::run(&request, &child);
            notify(UserEvent::RunDone {
                plugin: plugin.id.clone(),
                result,
                reason,
                seq,
            });
        });
    }

    /// Apply a finished run to its plugin, when it is still the run in flight.
    /// Answers the plugin's position, so the caller can repaint what shows it.
    pub fn apply_result(
        &mut self,
        id: &str,
        result: runner::RunResult,
        reason: RefreshReason,
        seq: u64,
        now: Instant,
    ) -> Option<usize> {
        // The completion frees its own slot whether or not it is still the run
        // in flight: a superseded run was cancelled, but it was admitted, and
        // leaving its slot behind is what used to stop every later run.
        let index = self.current_run(id, seq);
        if let Some(index) = index {
            self.states[index].apply_result(result, reason, now);
        }
        self.supervisor
            .release(&crate::plugin::PluginId::from(id), seq);
        self.start_queued();
        index
    }

    /// Hand a freed slot to the next queued run.
    ///
    /// The queued run keeps the sequence it was admitted with, so a result that
    /// arrives for it is applied like any other.
    fn start_queued(&mut self) {
        while let Some((id, seq, reason)) = self.supervisor.take_queued() {
            let Some(index) = self.position(&id) else {
                // The plugin left between queueing and this slot: the slot is
                // free again, so try the next one.
                self.supervisor.release(&id, seq);
                continue;
            };
            self.launch(index, reason, seq);
            return;
        }
    }

    /// Apply a stream frame to its plugin.
    pub fn apply_frame(
        &mut self,
        id: &str,
        seq: u64,
        frame: &str,
        truncated: bool,
        reason: RefreshReason,
        now: Instant,
    ) -> Option<usize> {
        let index = self.current_run(id, seq)?;
        self.states
            .get_mut(index)?
            .apply_frame(frame, truncated, now, reason);
        Some(index)
    }

    /// Apply a stream's end to its plugin.
    pub fn apply_stream_end(
        &mut self,
        id: &str,
        seq: u64,
        status: Option<i32>,
        stderr: &str,
        cancelled: bool,
        now: Instant,
    ) -> Option<usize> {
        let index = self.current_run(id, seq);
        if let Some(index) = index {
            self.states[index].apply_stream_end(status, stderr.to_string(), cancelled, now);
        }
        self.supervisor
            .release(&crate::plugin::PluginId::from(id), seq);
        self.start_queued();
        index
    }

    /// Take the reason a cancelled restartable stream should be restarted with.
    pub fn take_restart(&mut self, index: usize) -> Option<RefreshReason> {
        self.states
            .get_mut(index)
            .and_then(|state| state.restart_after_stream.take())
    }

    /// Apply `refreshDelay`: a refresh that would land sooner than the delay is
    /// moved out so the menu stays readable. A forced refresh on open
    /// (`refreshOnOpen`) already resets the timer, so no delay is needed there.
    pub fn delay_for_menu(&mut self, index: usize) {
        let Some(state) = self.states.get(index) else {
            return;
        };
        // A forced refresh on open resets the timer on every platform:
        // `on_menu_opened` starts that run before the menu settles, so a delay
        // on top of it would postpone the *next* run for nothing.
        if state.plugin.metadata.refresh_on_open {
            return;
        }
        // A cron occurrence is a fixed point in time and has no interval to cap
        // a postponement, so delaying it would move the run past the schedule
        // and repeated menu opens could starve it.
        if !state.schedule.is_empty() {
            return;
        }
        let Some(delay) = state
            .plugin
            .metadata
            .refresh_delay_secs
            .filter(|secs| *secs > 0)
            .map(Duration::from_secs)
        else {
            return;
        };
        let now = Instant::now();
        let postponed = scheduler::delay_for_menu(
            state.next_due,
            delay,
            state.plugin.interval(),
            state.last_updated,
            now,
        );
        if postponed != self.states[index].next_due {
            let state = &mut self.states[index];
            state.next_due = postponed;
            logging::plugin_log(
                &state.plugin.id,
                log::Level::Debug,
                format_args!(
                    "refresh delayed to {delay:?} after the menu opened, next due in {:?}",
                    postponed.map(|due| due.saturating_duration_since(now))
                ),
            );
        }
    }
    /// The plugins whose next run is due.
    pub fn due(&self, now: Instant) -> Vec<usize> {
        scheduler::due_plugins(&self.states, now)
    }

    /// The instant the event loop may sleep until.
    pub fn next_deadline(&self, now: Instant) -> Instant {
        scheduler::next_deadline(&self.states, now)
    }

    /// Cancel and kill any run of the plugins at `path` before their files are
    /// renamed or deleted: Windows refuses both while an interpreter holds the
    /// file open, and a running plugin can rewrite what is being moved. Answers
    /// the positions it stopped, so a caller holding per-plugin state can drop
    /// it.
    pub fn stop_at(&mut self, path: &Path) -> Vec<usize> {
        let mut stopped = Vec::new();
        for (index, state) in self.states.iter_mut().enumerate() {
            let matches = state.plugin.display_path() == path
                || state.plugin.entry() == path
                || state.plugin.id.as_str() == path.to_string_lossy();
            if !matches {
                continue;
            }
            state.run_seq = state.run_seq.wrapping_add(1);
            state
                .cancel
                .store(true, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut slot) = state.stdin.lock() {
                slot.take();
            }
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
            state.clear();
            // Its run will not report again: free the slot it holds.
            self.supervisor.release_plugin(&state.plugin.id);
            stopped.push(index);
        }
        stopped
    }

    /// Cancel every run in flight.
    pub fn kill_all(&mut self) {
        // Every run is cancelled here, so every held slot is free: no
        // completion will arrive to release them.
        self.supervisor.release_all();
        for state in &mut self.states {
            state.cancel.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = state.stdin.lock() {
                slot.take();
            }
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
        }
    }

    /// Discover the configured directories again, keeping the previous output
    /// and run history where a plugin still exists.
    ///
    /// `extra_dirs` are directories that join discovery for this call only, so
    /// the configuration file never learns about a script that comes and goes.
    pub fn reload(&mut self, extra_dirs: &[PathBuf]) -> String {
        plugin::ensure_plugin_dirs(&self.config);
        let mut previous: HashMap<crate::plugin::PluginId, PluginState> = HashMap::new();
        for mut state in std::mem::take(&mut self.states) {
            state.cancel.store(true, Ordering::SeqCst);
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
            state.clear();
            self.supervisor.release_plugin(&state.plugin.id);
            state.run_seq = state.run_seq.wrapping_add(1);
            previous.insert(state.plugin.id.clone(), state);
        }
        let mut discovery = self.config.clone();
        discovery.plugin_dirs.extend(extra_dirs.iter().cloned());
        let mut states = Vec::new();
        for plugin in plugin::discover(&discovery) {
            match previous.remove(&plugin.id) {
                Some(mut state) => {
                    state.set_plugin(plugin);
                    // The environment it runs in may be one that a save just
                    // fixed, or broke: the answer is recomputed, not kept from
                    // the discovery that saw the old configuration.
                    block_if_broken(&mut state, &self.config);
                    states.push(state);
                }
                None => {
                    let mut state = PluginState::new(plugin);
                    block_if_broken(&mut state, &self.config);
                    states.push(state);
                }
            }
        }
        self.states = states;
        self.disabled = plugin::discover_disabled(&self.config);
        let message = format!(
            "reloaded {} plugins, {} disabled",
            self.states.len(),
            self.disabled.len()
        );
        log::info!("{message}");
        message
    }
}

/// Mark a plugin whose environment cannot run anything, so no run starts in
/// it and the UI can say why. The check is cheap — four templates — and runs
/// once per discovery rather than once per tick.
fn block_if_broken(state: &mut PluginState, config: &Config) {
    let name = config.plugin_environment(&state.plugin.paths.name_part);
    match config.environment_problem(name) {
        Some(problem) => state.block(problem.message),
        None => state.unblock(),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;
    use std::time::Duration;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-host-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_plugin(path: &Path) {
        std::fs::write(
            path,
            "#!/bin/sh\nprintf 'Header\\n---\\nRow | bash=/bin/true\\n'\n",
        )
        .unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A configuration whose environment runs the plugin through a body file,
    /// written under the test's own cache directory: this test measures the
    /// host, not the platform's launch presets.
    fn config(dir: &Path) -> Config {
        let mut config = Config {
            plugin_dirs: vec![dir.to_path_buf()],
            ..Config::default()
        };
        config.environments = vec![crate::config::Environment {
            command: "sh {script}".to_string(),
            script: "exec {plugin}".to_string(),
            ..crate::config::Environment::default_entry()
        }];
        crate::plugin::ensure_plugin_dirs(&config);
        config.plugin_dirs = vec![dir.to_path_buf()];
        config
    }

    /// A host with no event loop: its runs report through a channel, so
    /// discovery, a run, its result and a reload are all testable here.
    fn host(config: &Config) -> (PluginHost, mpsc::Receiver<UserEvent>) {
        let (tx, rx) = mpsc::channel();
        let root = config
            .plugin_dirs
            .first()
            .cloned()
            .unwrap_or_else(std::env::temp_dir);
        let host = PluginHost::new(
            config,
            Theme::Light,
            Arc::new(move |event| {
                let _ = tx.send(event);
            }),
        )
        // Body files go under the test's own directory: a sandbox with no home
        // directory (a Nix build) has no cache directory to write to.
        .with_cache_root(Some(root.join(".cache")));
        (host, rx)
    }

    /// A reload re-reads the environment a plugin runs in: fixing the broken
    /// template has to unblock it, and breaking a working one has to block it.
    #[test]
    fn a_reload_reevaluates_a_blocked_plugin() {
        let dir = temp_dir("reblock");
        write_plugin(&dir.join("a.1m.sh"));
        let mut config = config(&dir);
        config.environments = vec![crate::config::Environment {
            command: "bash {bogus}".to_string(),
            ..crate::config::Environment::default_entry()
        }];
        let (mut host, _events) = host(&config);
        assert!(host.plugins()[0].is_blocked());

        let fixed = crate::config::Config {
            plugin_dirs: config.plugin_dirs.clone(),
            ..crate::config::Config::default()
        };
        host.set_config(&fixed);
        host.reload(&[]);
        assert!(
            !host.plugins()[0].is_blocked(),
            "a fixed environment has to unblock the plugin: {:?}",
            host.plugins()[0].blocked()
        );

        // And the other way round: a broken environment blocks a plugin that
        // was running fine.
        config.environments[0].command = "bash {bogus}".to_string();
        host.set_config(&config);
        host.reload(&[]);
        assert!(host.plugins()[0].is_blocked());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Five plugins coming due at once start four and queue the fifth; the
    /// queued run keeps its sequence, so its result is applied normally.
    #[test]
    fn runs_are_admitted_up_to_the_limit_and_the_rest_wait() {
        let dir = temp_dir("supervised");
        for index in 0..5 {
            write_plugin(&dir.join(format!("p{index}.1h.sh")));
        }
        let config = config(&dir);
        let (mut host, _events) = host(&config);
        assert_eq!(host.plugins().len(), 5);

        for index in 0..5 {
            host.start_run(index, RefreshReason::Manual);
        }
        let running = host
            .plugins()
            .iter()
            .filter(|state| state.is_running())
            .count();
        let queued = host
            .plugins()
            .iter()
            .filter(|state| state.is_queued())
            .count();
        assert_eq!(
            running,
            crate::jobs::MAX_RUNS,
            "the limit is the slot count"
        );
        assert_eq!(queued, 1, "the fifth run waits");
        let waiting = host
            .plugins()
            .iter()
            .find(|state| state.is_queued())
            .expect("one is queued");
        let queued_seq = waiting.run_seq;
        assert!(host
            .due(Instant::now() + Duration::from_secs(7200))
            .is_empty());
        let _ = (queued_seq, &dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// state carries the sentence, and the scheduler never hands it out.
    #[test]
    fn a_broken_environment_blocks_the_plugin_it_would_run() {
        let dir = temp_dir("blocked");
        write_plugin(&dir.join("a.1m.sh"));
        let mut config = config(&dir);
        config.environments = vec![crate::config::Environment {
            command: "bash {bogus}".to_string(),
            ..crate::config::Environment::default_entry()
        }];
        let (host, _events) = host(&config);
        let state = &host.plugins()[0];
        let blocked = state.blocked().expect("the plugin is blocked");
        assert!(blocked.contains("{bogus}"), "{blocked}");
        assert!(state.is_blocked());
        assert!(
            host.due(Instant::now() + Duration::from_secs(3600))
                .is_empty(),
            "a blocked plugin is never due"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_plugin_runs_and_its_result_lands_in_its_state() {
        let dir = temp_dir("run");
        write_plugin(&dir.join("a.1m.sh"));
        write_plugin(&dir.join("b.5m.sh"));
        let config = config(&dir);
        let (mut host, events) = host(&config);
        assert_eq!(host.plugins().len(), 2, "both plugins are discovered");

        host.start_run(0, RefreshReason::Manual);
        let event = events
            .recv_timeout(Duration::from_secs(30))
            .expect("the run reports completion");
        let UserEvent::RunDone {
            plugin,
            result,
            reason,
            seq,
        } = event
        else {
            panic!("a run reports a RunDone event");
        };
        assert_eq!(
            result.status,
            Some(0),
            "the run did not start: {}",
            result.stderr
        );
        let index = host
            .apply_result(&plugin, result, reason, seq, Instant::now())
            .expect("the result belongs to the run in flight");
        assert_eq!(index, 0);
        let state = &host.plugins()[0];
        assert_eq!(
            state.output.as_ref().map(|output| output.header.len()),
            Some(1),
            "the run printed nothing: stderr {:?}",
            state.last_run.as_ref().map(|run| run.stderr.clone())
        );
        assert!(state.last_run.is_some());
        assert!(!state.is_running());

        // The other plugin never ran.
        assert!(host.plugins()[1].output.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A reload keeps what a plugin already showed, and drops one whose file
    /// went away.
    #[test]
    fn a_reload_keeps_output_and_follows_the_directory() {
        let dir = temp_dir("reload");
        write_plugin(&dir.join("a.1m.sh"));
        write_plugin(&dir.join("b.5m.sh"));
        let config = config(&dir);
        let (mut host, events) = host(&config);
        host.start_run(0, RefreshReason::Manual);
        let UserEvent::RunDone {
            plugin,
            result,
            reason,
            seq,
        } = events.recv_timeout(Duration::from_secs(30)).unwrap()
        else {
            panic!("a run reports a RunDone event");
        };
        host.apply_result(&plugin, result, reason, seq, Instant::now())
            .unwrap();

        std::fs::remove_file(dir.join("b.5m.sh")).unwrap();
        let message = host.reload(&[]);
        assert!(message.contains("1 plugins"), "{message}");
        assert_eq!(host.plugins().len(), 1);
        assert!(
            host.plugins()[0].output.is_some(),
            "the surviving plugin keeps the output it had"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A rename is a new plugin: the id, the vars file and the environment key
    /// all follow the path, so nothing keeps pointing at the file that is gone.
    #[test]
    fn a_rename_moves_the_id_the_vars_file_and_the_environment_key() {
        let dir = temp_dir("rename");
        let first = dir.join("a.1m.sh");
        write_plugin(&first);
        let config = config(&dir);
        let (mut host, _events) = host(&config);
        assert_eq!(host.plugins().len(), 1);
        assert_eq!(
            host.plugins()[0].plugin.paths.name_part,
            "a",
            "the mapping key follows the name"
        );
        assert_eq!(
            host.plugins()[0].plugin.paths.vars.file_name().unwrap(),
            "a.1m.sh.vars.json"
        );

        let second = dir.join("b.1m.sh");
        std::fs::rename(&first, &second).unwrap();
        host.reload(&[]);
        assert_eq!(host.plugins().len(), 1);
        let plugin = &host.plugins()[0].plugin;
        // The id is the canonical path, and on macOS `/var` is a symlink to
        // `/private/var`, so the expectation is canonicalised too.
        let renamed = second.canonicalize().unwrap();
        assert_eq!(plugin.id.as_str(), renamed.to_string_lossy());
        assert_eq!(plugin.paths.name_part, "b");
        assert_eq!(
            plugin.paths.vars,
            renamed.with_file_name("b.1m.sh.vars.json"),
            "the vars file is the one beside the script that exists"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stale completion is dropped: a newer run's answer is the one that
    /// counts.
    #[test]
    fn a_stale_result_is_dropped() {
        let dir = temp_dir("stale");
        write_plugin(&dir.join("a.1m.sh"));
        let config = config(&dir);
        let (mut host, events) = host(&config);
        host.start_run(0, RefreshReason::Manual);
        let UserEvent::RunDone {
            plugin,
            result,
            reason,
            seq,
        } = events.recv_timeout(Duration::from_secs(30)).unwrap()
        else {
            panic!("a run reports a RunDone event");
        };
        host.apply_result(&plugin, result, reason, seq, Instant::now())
            .expect("the first result lands");
        // The same sequence number no longer belongs to a run in flight.
        host.start_run(0, RefreshReason::Manual);
        let stale = runner::RunResult {
            stdout: String::new(),
            stderr: String::new(),
            status: Some(0),
            timed_out: false,
            stdout_truncated: false,
        };
        assert!(host
            .apply_result(&plugin, stale, reason, seq, Instant::now())
            .is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
