use std::error::Error;
use std::fmt;
use std::io;
use std::process::Output;
use std::time::Duration;

/// Git process and input failures. Command arguments and remote URLs are never stored here.
#[derive(Debug)]
pub enum GitError {
    Cancelled,
    TimedOut {
        operation: &'static str,
        timeout: Duration,
    },
    InvalidInput(&'static str),
    Io {
        operation: &'static str,
        source: io::Error,
    },
    Command {
        operation: &'static str,
        code: Option<i32>,
        detail: Option<String>,
    },
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Git operation cancelled"),
            Self::TimedOut { operation, timeout } => {
                write!(
                    f,
                    "Git {operation} timed out after {:.1}s",
                    timeout.as_secs_f64()
                )
            }
            Self::InvalidInput(message) => write!(f, "invalid Git input: {message}"),
            Self::Io { operation, source } => write!(f, "Git {operation} failed: {source}"),
            Self::Command {
                operation,
                code,
                detail,
            } => {
                if let Some(detail) = detail.as_deref().filter(|d| !d.is_empty()) {
                    write!(f, "Git {operation} failed: {detail}")
                } else {
                    write!(f, "Git {operation} exited unsuccessfully ({code:?})")
                }
            }
        }
    }
}

impl Error for GitError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Redact any `scheme://user:pass@host` credentials from a URL string for safe logs/traces.
pub fn redact_url_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(scheme_pos) = rest.find("://") {
        let split = scheme_pos + 3;
        out.push_str(&rest[..split]);
        rest = &rest[split..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ')' | '>'))
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        if let Some(at_pos) = candidate.find('@') {
            let authority_prefix = &candidate[..at_pos];
            if !authority_prefix.contains('/') {
                out.push_str("<redacted>@");
                out.push_str(&candidate[at_pos + 1..]);
                rest = &rest[end..];
                continue;
            }
        }
        out.push_str(candidate);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

pub(crate) fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

pub(crate) fn is_git_progress_line(line: &str) -> bool {
    const PROGRESS_PREFIXES: &[&str] = &[
        "Updating files:",
        "Receiving objects:",
        "Resolving deltas:",
        "Counting objects:",
        "Compressing objects:",
        "Checking out files:",
        "Filtering content:",
    ];
    PROGRESS_PREFIXES
        .iter()
        .any(|prefix| line.starts_with(prefix))
}

pub(crate) fn command_error(operation: &'static str, output: &Output) -> GitError {
    let stderr_text = String::from_utf8_lossy(&output.stderr);
    let meaningful: Vec<&str> = stderr_text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| {
            !line.is_empty() && !line.starts_with("hint:") && !is_git_progress_line(line)
        })
        .collect();
    let raw_line = meaningful
        .iter()
        .copied()
        .find(|line| line.starts_with("fatal:") || line.starts_with("error:"))
        .or_else(|| meaningful.last().copied())
        .map(|line| {
            line.strip_prefix("fatal:")
                .or_else(|| line.strip_prefix("error:"))
                .map(str::trim)
                .unwrap_or(line)
        })
        .unwrap_or("");
    let detail = if raw_line.is_empty() {
        None
    } else {
        let sanitized = redact_url_credentials(raw_line);
        let mut chars = sanitized.chars();
        let mut truncated: String = chars.by_ref().take(220).collect();
        if chars.next().is_some() {
            truncated.push('…');
        }
        Some(truncated)
    };
    GitError::Command {
        operation,
        code: output.status.code(),
        detail,
    }
}

pub(crate) fn success(operation: &'static str, output: Output) -> Result<Output, GitError> {
    if output.status.success() {
        Ok(output)
    } else {
        Err(command_error(operation, &output))
    }
}
