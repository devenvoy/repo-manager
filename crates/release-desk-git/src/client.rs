use crate::credential::{GitCredentialContext, shell_quote, to_base64};
use crate::error::GitError;
use crate::{
    DEFAULT_LOCAL_GIT_TIMEOUT, DEFAULT_NETWORK_MAX_TIMEOUT, DEFAULT_NETWORK_STALL_TIMEOUT,
    DEFAULT_TERMINATION_GRACE, perf,
};
use std::ffi::OsStr;
use std::io::Read as _;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Runs system Git without a shell or command-line credentials.
#[derive(Clone, Debug)]
pub struct GitClient {
    pub(crate) executable: std::ffi::OsString,
    pub(crate) credential: Option<GitCredentialContext>,
    pub(crate) token: Option<String>,
    pub(crate) codecommit_credentials: bool,
    pub(crate) credential_manager: bool,
    pub(crate) timeout: Option<Duration>,
    pub(crate) stall_timeout: Option<Duration>,
    pub(crate) termination_grace: Duration,
    pub(crate) low_io_priority: bool,
}

impl Default for GitClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GitClient {
    pub fn new() -> Self {
        Self {
            executable: default_git_executable(),
            credential: None,
            token: None,
            codecommit_credentials: false,
            credential_manager: false,
            timeout: None,
            stall_timeout: None,
            termination_grace: DEFAULT_TERMINATION_GRACE,
            low_io_priority: false,
        }
    }

    /// Override the per-subprocess execution timeout (falls back to operation defaults when unset).
    pub fn with_executable(mut self, executable: impl Into<std::ffi::OsString>) -> Self {
        self.executable = executable.into();
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Override the network inactivity stall timeout (when no stdout/stderr bytes arrive).
    pub fn with_stall_timeout(mut self, timeout: Duration) -> Self {
        self.stall_timeout = Some(timeout);
        self
    }

    /// Override the SIGTERM-to-SIGKILL grace period used on cancellation or timeout.
    pub fn with_termination_grace(mut self, grace: Duration) -> Self {
        self.termination_grace = grace;
        self
    }

    /// Run spawned git subprocesses at background/throttled I/O priority when supported by the OS.
    pub fn with_low_io_priority(mut self, enabled: bool) -> Self {
        self.low_io_priority = enabled;
        self
    }

    /// Use a selected credential for this exact remote; no token is stored here.
    pub fn with_credential(mut self, credential: GitCredentialContext) -> Self {
        self.credential = Some(credential);
        self
    }

    /// Supply an authentication token used for HTTPS Basic Authorization header (e.g. from `gh auth token`).
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    /// Use the AWS CLI's CodeCommit Git credential helper for an AWS remote.
    pub fn with_codecommit_credentials(mut self) -> Self {
        self.codecommit_credentials = true;
        self
    }

    /// Ask Git Credential Manager for a fresh credential on each Git operation.
    pub fn with_credential_manager(mut self) -> Self {
        self.credential_manager = true;
        self
    }

    pub(crate) fn validate_credential_remote(&self, remote_url: &str) -> Result<(), GitError> {
        if self
            .credential
            .as_ref()
            .is_some_and(|credential| credential.remote_url != remote_url)
        {
            return Err(GitError::InvalidInput(
                "credential is scoped to a different remote",
            ));
        }
        Ok(())
    }

    pub(crate) fn effective_limits(&self, operation: &str) -> (Option<Duration>, Option<Duration>) {
        if let Some(custom) = self.timeout {
            return (Some(custom), self.stall_timeout);
        }
        if is_network_operation(operation) {
            (
                Some(DEFAULT_NETWORK_MAX_TIMEOUT),
                Some(self.stall_timeout.unwrap_or(DEFAULT_NETWORK_STALL_TIMEOUT)),
            )
        } else if matches!(operation, "fast-forward" | "set up local branch") {
            // Do not kill local working-tree writes mid-checkout regardless of disk speed.
            (None, None)
        } else {
            (Some(DEFAULT_LOCAL_GIT_TIMEOUT), None)
        }
    }

    pub(crate) fn run<I, S>(
        &self,
        path: Option<&Path>,
        operation: &'static str,
        args: I,
    ) -> Result<Output, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let t = perf::start();
        let (hard_timeout, stall_timeout) = self.effective_limits(operation);
        let output = self.run_with_limits(path, operation, args, None, hard_timeout, stall_timeout);
        perf::record_subprocess(
            operation,
            t,
            output.as_ref().ok().and_then(|o| o.status.code()),
        );
        output
    }

    pub(crate) fn run_cancellable<I, S>(
        &self,
        path: Option<&Path>,
        operation: &'static str,
        args: I,
        cancelled: &AtomicBool,
    ) -> Result<Output, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let (hard_timeout, stall_timeout) = self.effective_limits(operation);
        self.run_with_limits(
            path,
            operation,
            args,
            Some(cancelled),
            hard_timeout,
            stall_timeout,
        )
    }

    pub(crate) fn run_maybe_cancellable<I, S>(
        &self,
        path: Option<&Path>,
        operation: &'static str,
        args: I,
        cancelled: Option<&AtomicBool>,
    ) -> Result<Output, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        match cancelled {
            Some(flag) => self.run_cancellable(path, operation, args, flag),
            None => self.run(path, operation, args),
        }
    }

    /// Run `git status` without imposing the fixed 30s default timeout when no explicit timeout
    /// was configured, so slow external/USB/network drives can complete instead of aborting.
    pub(crate) fn run_inspect_status<I, S>(
        &self,
        path: &Path,
        args: I,
        cancelled: Option<&AtomicBool>,
    ) -> Result<Output, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let t = perf::start();
        let output = self.run_with_limits(
            Some(path),
            "inspect changes",
            args,
            cancelled,
            self.timeout,
            self.stall_timeout,
        );
        perf::record_subprocess(
            "inspect changes",
            t,
            output.as_ref().ok().and_then(|o| o.status.code()),
        );
        output
    }

    pub(crate) fn run_with_limits<I, S>(
        &self,
        path: Option<&Path>,
        operation: &'static str,
        args: I,
        cancelled: Option<&AtomicBool>,
        hard_timeout: Option<Duration>,
        stall_timeout: Option<Duration>,
    ) -> Result<Output, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        if cancelled.is_some_and(|c| c.load(Ordering::Acquire)) {
            return Err(GitError::Cancelled);
        }
        let start = Instant::now();
        let last_activity_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
        perf::record_spawn();
        let mut child = self
            .command(path, operation, args)?
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| GitError::Io { operation, source })?;
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let act_out = last_activity_ms.clone();
        let out_handle = stdout_pipe.map(|mut p| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while let Ok(n) = p.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    act_out.store(start.elapsed().as_millis() as u64, Ordering::Release);
                    buf.extend_from_slice(&chunk[..n]);
                }
                buf
            })
        });
        let act_err = last_activity_ms.clone();
        let err_handle = stderr_pipe.map(|mut p| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while let Ok(n) = p.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    act_err.store(start.elapsed().as_millis() as u64, Ordering::Release);
                    buf.extend_from_slice(&chunk[..n]);
                }
                buf
            })
        });

        let mut poll_ms = 1u64;
        loop {
            if let Some(status) = child
                .try_wait()
                .map_err(|source| GitError::Io { operation, source })?
            {
                let stdout = out_handle.and_then(|h| h.join().ok()).unwrap_or_default();
                let stderr = err_handle.and_then(|h| h.join().ok()).unwrap_or_default();
                if cancelled.is_some_and(|c| c.load(Ordering::Acquire)) {
                    return Err(GitError::Cancelled);
                }
                return Ok(Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            if cancelled.is_some_and(|c| c.load(Ordering::Acquire)) {
                kill_process_group(&mut child, self.termination_grace);
                let _ = out_handle.map(|h| h.join());
                let _ = err_handle.map(|h| h.join());
                return Err(GitError::Cancelled);
            }
            let elapsed = start.elapsed();
            let idle = elapsed.saturating_sub(Duration::from_millis(
                last_activity_ms.load(Ordering::Acquire),
            ));
            let stalled = stall_timeout.is_some_and(|st| idle >= st);
            let timed_out = hard_timeout.is_some_and(|ht| elapsed >= ht);
            if timed_out || stalled {
                kill_process_group(&mut child, self.termination_grace);
                let _ = out_handle.map(|h| h.join());
                let _ = err_handle.map(|h| h.join());
                return Err(GitError::TimedOut {
                    operation,
                    timeout: if stalled {
                        stall_timeout.or(hard_timeout).unwrap_or(Duration::ZERO)
                    } else {
                        hard_timeout.unwrap_or(Duration::ZERO)
                    },
                });
            }
            std::thread::sleep(Duration::from_millis(poll_ms));
            poll_ms = (poll_ms * 2).min(20);
        }
    }

    pub(crate) fn command<I, S>(
        &self,
        path: Option<&Path>,
        operation: &str,
        args: I,
    ) -> Result<Command, GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = if self.low_io_priority {
            background_io_command(&self.executable)
        } else {
            Command::new(&self.executable)
        };
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            command.process_group(0);
        }
        // Keep credential helpers and isolated config scoped to network operations.
        if is_network_operation(operation) {
            if let Some(credential) = &self.credential {
                let helper = format!(
                    "!{} --git-credential-helper",
                    shell_quote(
                        credential
                            .helper_executable
                            .to_str()
                            .ok_or(GitError::InvalidInput("invalid helper path"))?
                    )
                );
                command
                    .args([
                        "-c",
                        "credential.helper=",
                        "-c",
                        &format!("credential.helper={helper}"),
                        "-c",
                        "credential.useHttpPath=true",
                        "-c",
                        "http.followRedirects=false",
                        "-c",
                        "http.extraHeader=",
                        "-c",
                        "credential.interactive=never",
                        "-c",
                        "core.hooksPath=/dev/null",
                    ])
                    .env("REPO_MANAGER_CREDENTIAL_REF", &credential.credential_ref)
                    .env("REPO_MANAGER_CREDENTIAL_HOST", &credential.host)
                    .env("REPO_MANAGER_CREDENTIAL_PATH", &credential.path)
                    .env("REPO_MANAGER_CREDENTIAL_USERNAME", &credential.username)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .env_remove("GIT_CONFIG_COUNT")
                    .env("GIT_ASKPASS", "")
                    .env("SSH_ASKPASS", "");
                for key in [
                    "GIT_TRACE",
                    "GIT_TRACE_CURL",
                    "GIT_TRACE_CURL_NO_DATA",
                    "GIT_TRACE_PACKET",
                    "GIT_TRACE2",
                    "GIT_TRACE2_EVENT",
                    "GIT_TRACE2_PERF",
                ] {
                    command.env_remove(key);
                }
            } else if self.credential_manager {
                command
                    .args([
                        "-c",
                        "credential.helper=",
                        "-c",
                        "credential.helper=!git-credential-manager",
                        "-c",
                        "credential.useHttpPath=true",
                        "-c",
                        "http.followRedirects=false",
                        "-c",
                        "http.extraHeader=",
                        "-c",
                        "core.hooksPath=/dev/null",
                    ])
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null");
            } else if self.codecommit_credentials {
                command
                    .args([
                        "-c",
                        "credential.helper=",
                        "-c",
                        "credential.helper=!aws codecommit credential-helper $@",
                        "-c",
                        "credential.useHttpPath=true",
                        "-c",
                        "credential.interactive=never",
                        "-c",
                        "http.followRedirects=false",
                    ])
                    .env("GIT_TERMINAL_PROMPT", "0");
            } else if let Some(token) = &self.token {
                let b64 = to_base64(format!("x-access-token:{token}").as_bytes());
                let header = format!("http.extraHeader=Authorization: Basic {b64}");
                command
                    .args(["-c", "credential.interactive=never", "-c", &header])
                    .env("GIT_TERMINAL_PROMPT", "0");
            }
        }
        // macOS apps launched from Finder/Dock often omit LANG/LC_CTYPE, falling back to C locale.
        if std::env::var_os("LC_ALL").is_none()
            && std::env::var_os("LC_CTYPE").is_none()
            && std::env::var_os("LANG").is_none()
        {
            command.env("LC_CTYPE", "UTF-8");
        }
        command
            .args(args)
            .stdin(Stdio::null())
            .env("GIT_TERMINAL_PROMPT", "0");
        if let Some(path) = path {
            command.current_dir(path);
        }
        Ok(command)
    }
}

pub(crate) fn is_network_operation(operation: &str) -> bool {
    matches!(
        operation,
        "clone" | "fetch" | "fetch origin" | "verify remote origin" | "query remote branch"
    )
}

/// Prefer a user-installed Git binary on macOS when launched from Finder/Dock with a minimal PATH.
pub(crate) fn default_git_executable() -> std::ffi::OsString {
    #[cfg(target_os = "macos")]
    {
        for candidate in ["/opt/homebrew/bin/git", "/usr/local/bin/git"] {
            if Path::new(candidate).is_file() {
                return candidate.into();
            }
        }
    }
    "git".into()
}

/// Platform abstraction to run background git subprocesses at throttled I/O priority.
pub(crate) fn background_io_command(executable: &OsStr) -> Command {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("/usr/sbin/taskpolicy");
        cmd.arg("-b").arg(executable);
        cmd
    }
    #[cfg(target_os = "linux")]
    {
        let mut cmd = Command::new("ionice");
        cmd.args(["-c", "3"]).arg(executable);
        cmd
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Command::new(executable)
    }
}

/// Gracefully send SIGTERM to the entire process group, wait up to `grace`, then escalate to SIGKILL.
pub(crate) fn kill_process_group(child: &mut Child, grace: Duration) {
    #[cfg(unix)]
    {
        let pgid = child.id();
        let _ = Command::new("/bin/kill")
            .args(["-TERM", &format!("-{pgid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = Command::new("/bin/kill")
            .args(["-KILL", &format!("-{pgid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}
