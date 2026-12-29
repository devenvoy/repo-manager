use crate::error::GitError;

/// Non-secret metadata used by the per-command credential helper.
#[derive(Clone, Debug)]
pub struct GitCredentialContext {
    pub(crate) helper_executable: std::path::PathBuf,
    pub(crate) credential_ref: String,
    pub(crate) host: String,
    pub(crate) path: String,
    pub(crate) username: String,
    pub(crate) remote_url: String,
}

impl GitCredentialContext {
    /// Scope a Keychain reference to one HTTPS GitHub or GitLab repository.
    pub fn new(
        helper_executable: std::path::PathBuf,
        credential_ref: String,
        remote_url: &str,
    ) -> Result<Self, GitError> {
        if !helper_executable.is_absolute()
            || helper_executable.to_str().is_none()
            || credential_ref.is_empty()
            || credential_ref.chars().any(char::is_control)
        {
            return Err(GitError::InvalidInput(
                "invalid credential helper configuration",
            ));
        }
        let expected_username = if remote_url.starts_with("https://github.com/") {
            "x-access-token"
        } else if remote_url.starts_with("https://gitlab.com/") {
            "oauth2"
        } else {
            return Err(GitError::InvalidInput(
                "project credentials are not supported for this host",
            ));
        };
        let host = remote_url
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .map(|(host, _)| host)
            .ok_or(GitError::InvalidInput("remote has no repository path"))?;
        Self::for_provider(
            helper_executable,
            credential_ref,
            remote_url,
            host,
            expected_username,
        )
    }

    /// Scope a selected provider credential to an exact HTTPS remote and host.
    pub fn for_provider(
        helper_executable: std::path::PathBuf,
        credential_ref: String,
        remote_url: &str,
        expected_host: &str,
        username: &str,
    ) -> Result<Self, GitError> {
        if !helper_executable.is_absolute()
            || helper_executable.to_str().is_none()
            || credential_ref.is_empty()
            || credential_ref.chars().any(char::is_control)
            || username.is_empty()
            || username.chars().any(char::is_control)
            || expected_host.is_empty()
            || !expected_host
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b':'))
        {
            return Err(GitError::InvalidInput(
                "invalid credential helper configuration",
            ));
        }
        let rest = remote_url
            .strip_prefix("https://")
            .ok_or(GitError::InvalidInput(
                "project credentials require an HTTPS remote",
            ))?;
        let (host, path) = rest
            .split_once('/')
            .ok_or(GitError::InvalidInput("remote has no repository path"))?;
        if host != expected_host {
            return Err(GitError::InvalidInput(
                "remote host does not match the provider",
            ));
        }
        if path.is_empty()
            || path.starts_with('/')
            || path
                .chars()
                .any(|c| c.is_control() || matches!(c, '?' | '#' | '\\' | '@'))
            || path
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(GitError::InvalidInput("invalid HTTPS repository path"));
        }
        Ok(Self {
            helper_executable,
            credential_ref,
            host: host.into(),
            path: path.into(),
            username: username.into(),
            remote_url: remote_url.into(),
        })
    }
}

pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub(crate) fn to_base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub(crate) fn validate_branch(branch: &str) -> Result<(), GitError> {
    if branch.is_empty()
        || branch.starts_with('-')
        || branch.starts_with('/')
        || branch.ends_with('/')
        || branch.contains("..")
        || branch.contains("@{")
        || branch.contains("//")
        || branch
            .split('/')
            .any(|part| part == "." || part == ".." || part.ends_with(".lock"))
        || branch
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "~^:?*[\\".contains(c))
    {
        return Err(GitError::InvalidInput("invalid default branch"));
    }
    Ok(())
}

pub(crate) fn has_embedded_credentials(url: &str) -> bool {
    if let Some((scheme, after_scheme)) = url.split_once("://") {
        let authority = after_scheme.split('/').next().unwrap_or_default();
        if let Some((user, _)) = authority.split_once('@')
            && (scheme != "ssh" || user != "git")
        {
            return true;
        }
        return url.contains('?') || url.contains('#');
    }
    url.contains('@') && !url.starts_with("git@")
}
