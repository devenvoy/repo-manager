//! Git status checking, cloning, and local update controller.

mod cache_actions;
mod clone_jobs;
mod operations;
mod revalidate;

#[cfg(test)]
#[path = "tests_phase3.rs"]
mod phase3_clone_and_state_tests;

#[cfg(test)]
#[path = "tests_phase4.rs"]
mod phase4_cache_and_scheduler_tests;

#[cfg(test)]
#[path = "tests_layout.rs"]
mod step_f_layout_and_scroll_tests;

pub(crate) const CLONE_WORKERS: usize = 3;
pub(crate) const CLONE_PER_HOST_CAP: usize = 2;

/// The active Git operation shown in repository progress controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitActivity {
    Inspecting,
    Checking,
    Pulling,
}

#[derive(Clone, Debug)]
pub struct ProjectCacheStatus {
    pub project_id: u128,
    pub running: bool,
    pub recreate: bool,
    pub completed: usize,
    pub total: usize,
    pub detail: String,
    pub failed: bool,
}

pub(crate) enum ProjectCacheEvent {
    Progress(crate::modules::icon_agent::IconRefreshProgress),
    Finished(Result<(String, bool), String>),
}
