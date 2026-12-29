/// Live progress parsed from `git clone --progress`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CloneProgress {
    pub percent: Option<u8>,
    pub detail: String,
}

/// Parse a single progress line/CR chunk emitted by `git clone --progress`.
pub fn parse_git_progress(chunk: &str) -> Option<CloneProgress> {
    let trimmed = chunk.trim();
    if trimmed.is_empty() {
        return None;
    }
    let pct_pos = trimmed.find('%')?;
    let prefix = &trimmed[..pct_pos];
    let digits_start = prefix
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |idx| idx + 1);
    let pct: u8 = prefix[digits_start..].parse().ok()?;
    Some(CloneProgress {
        percent: Some(pct.min(100)),
        detail: trimmed.to_string(),
    })
}

/// The observed state of a managed clone relative to its tracked default branch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloneStatus {
    NotCloned,
    Current,
    Behind,
    Ahead,
    Diverged,
    Dirty,
    Detached,
    OtherBranch,
    Error,
}

/// A Git commit from the log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitCommit {
    pub hash: String,
    pub short_hash: String,
    pub author_name: String,
    pub date: String,
    pub message: String,
}

/// A snapshot of local and locally fetched remote revisions.
///
/// `remote_revision` is the last fetched `origin/<default_branch>` revision;
/// call [`GitClient::fetch`] before inspection when a fresh network view is needed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CloneState {
    pub status: CloneStatus,
    pub branch: Option<String>,
    pub local_revision: Option<String>,
    pub remote_revision: Option<String>,
    pub message: Option<String>,
}

impl CloneState {
    pub(crate) fn new(status: CloneStatus) -> Self {
        Self {
            status,
            branch: None,
            local_revision: None,
            remote_revision: None,
            message: None,
        }
    }
}

/// Outcome of a guarded clone or fast-forward operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncOutcome {
    Cloned { revision: String },
    FastForwarded { from: String, to: String },
    AlreadyCurrent,
    Skipped(CloneState),
}
