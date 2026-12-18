//! Runs `/theme` switches one at a time per server, whether they come from
//! the slash command or the dashboard's "Apply" buttons, and keeps each
//! server's latest switch so the dashboard can show its progress.
//!
//! The website cannot call Discord itself: the bot gives this a `Launcher`
//! when it starts (`set_launcher`), and the website hands it `SwitchJob`s.
//! `RunningSwitch` is the per-server lock; while one exists, another switch
//! in that server is refused.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use serde::Serialize;

/// Starts a switch in the background (the bot spawns a task).
pub type Launcher = Arc<dyn Fn(SwitchJob) + Send + Sync>;

/// A switch the dashboard asked for.
pub struct SwitchJob {
    pub guild_id: u64,
    /// Theme id, or `None` for the original names.
    pub target: Option<String>,
    /// Who asked, for the audit log.
    pub requested_by: String,
    /// Held until the switch ends.
    pub running: RunningSwitch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Running,
    Done,
    Failed,
}

/// What a finished switch did.
#[derive(Clone, Debug, Default, Serialize)]
pub struct SwitchSummary {
    pub renamed: usize,
    /// `"<channel>: <error>"` for each channel that could not be renamed.
    pub failures: Vec<String>,
    /// Included channels that already had the right name.
    pub unchanged: usize,
    /// Renamed by someone while the theme was on; their name was kept.
    pub kept: usize,
    /// Left out by the settings.
    pub skipped: usize,
}

/// A server's latest switch, for the dashboard.
#[derive(Clone, Debug, Serialize)]
pub struct JobStatus {
    pub state: JobState,
    /// Theme id, or `None` for the original names.
    pub theme: Option<String>,
    pub theme_name: String,
    /// `discord` (the slash command) or `dashboard`.
    pub source: &'static str,
    pub done: usize,
    pub total: usize,
    pub summary: Option<SwitchSummary>,
    pub error: Option<String>,
    /// Unix seconds.
    pub started_at: u64,
    pub finished_at: Option<u64>,
}

#[derive(Default)]
struct SwitcherData {
    launcher: Option<Launcher>,
    jobs: HashMap<u64, JobStatus>,
}

/// Shared by the bot and the website. Clones share the same data.
#[derive(Clone, Default)]
pub struct ThemeSwitcher {
    inner: Arc<Mutex<SwitcherData>>,
}

impl ThemeSwitcher {
    pub fn set_launcher(&self, launcher: Launcher) {
        self.with(|data| data.launcher = Some(launcher));
    }

    /// False until the bot has started (or with `RUN_BOT=false`).
    pub fn is_connected(&self) -> bool {
        self.with(|data| data.launcher.is_some())
    }

    pub fn status(&self, guild_id: u64) -> Option<JobStatus> {
        self.with(|data| data.jobs.get(&guild_id).cloned())
    }

    /// Marks a switch as running in a server, or `None` if one already is.
    pub fn start(
        &self,
        guild_id: u64,
        theme: Option<String>,
        theme_name: String,
        source: &'static str,
    ) -> Option<RunningSwitch> {
        self.with(|data| {
            if data
                .jobs
                .get(&guild_id)
                .is_some_and(|job| job.state == JobState::Running)
            {
                return None;
            }
            data.jobs.insert(
                guild_id,
                JobStatus {
                    state: JobState::Running,
                    theme,
                    theme_name,
                    source,
                    done: 0,
                    total: 0,
                    summary: None,
                    error: None,
                    started_at: unix_now(),
                    finished_at: None,
                },
            );
            Some(RunningSwitch {
                switcher: self.clone(),
                guild_id,
                finished: false,
            })
        })
    }

    /// Hands a job to the bot. Gives it back if the bot is not connected.
    pub fn launch(&self, job: SwitchJob) -> Result<(), SwitchJob> {
        match self.with(|data| data.launcher.clone()) {
            Some(launcher) => {
                launcher(job);
                Ok(())
            }
            None => Err(job),
        }
    }

    fn update(&self, guild_id: u64, change: impl FnOnce(&mut JobStatus)) {
        self.with(|data| {
            if let Some(job) = data.jobs.get_mut(&guild_id) {
                change(job);
            }
        });
    }

    // A panic while holding the lock cannot leave this data half-written in
    // a harmful way, so a poisoned lock is still used.
    fn with<T>(&self, f: impl FnOnce(&mut SwitcherData) -> T) -> T {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut guard)
    }
}

/// A running switch: the server's lock and progress. Dropping it without
/// `finish` or `fail` marks the switch as failed.
pub struct RunningSwitch {
    switcher: ThemeSwitcher,
    guild_id: u64,
    finished: bool,
}

impl RunningSwitch {
    pub fn progress(&self, done: usize, total: usize) {
        self.switcher.update(self.guild_id, |job| {
            job.done = done;
            job.total = total;
        });
    }

    pub fn finish(mut self, summary: SwitchSummary) {
        self.end(JobState::Done, Some(summary), None);
    }

    pub fn fail(mut self, error: String) {
        self.end(JobState::Failed, None, Some(error));
    }

    fn end(&mut self, state: JobState, summary: Option<SwitchSummary>, error: Option<String>) {
        self.finished = true;
        self.switcher.update(self.guild_id, |job| {
            job.state = state;
            job.summary = summary;
            job.error = error;
            job.finished_at = Some(unix_now());
        });
    }
}

impl Drop for RunningSwitch {
    fn drop(&mut self) {
        if !self.finished {
            self.end(
                JobState::Failed,
                None,
                Some("The switch stopped before it finished.".to_owned()),
            );
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_switch_at_a_time_per_server() {
        let switcher = ThemeSwitcher::default();
        let running = switcher
            .start(
                1,
                Some("christmas".to_owned()),
                "Christmas".to_owned(),
                "dashboard",
            )
            .unwrap();
        assert!(switcher.start(1, None, String::new(), "discord").is_none());
        assert!(switcher.start(2, None, String::new(), "discord").is_some());

        running.progress(3, 10);
        assert_eq!(switcher.status(1).unwrap().done, 3);
        running.finish(SwitchSummary {
            renamed: 10,
            ..SwitchSummary::default()
        });
        let status = switcher.status(1).unwrap();
        assert_eq!(status.state, JobState::Done);
        assert_eq!(status.summary.unwrap().renamed, 10);

        // Dropped without an ending: failed, and the server is free again.
        drop(switcher.start(1, None, String::new(), "discord"));
        assert_eq!(switcher.status(1).unwrap().state, JobState::Failed);
        assert!(switcher.start(1, None, String::new(), "discord").is_some());
    }

    #[test]
    fn jobs_need_the_bot() {
        let switcher = ThemeSwitcher::default();
        let running = switcher.start(1, None, String::new(), "dashboard").unwrap();
        let job = SwitchJob {
            guild_id: 1,
            target: None,
            requested_by: "test".to_owned(),
            running,
        };
        assert!(switcher.launch(job).is_err());
        assert!(!switcher.is_connected());
    }
}
