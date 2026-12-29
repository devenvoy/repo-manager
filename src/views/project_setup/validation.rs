//! Pure validation and viewport-sizing helpers for the Project Setup wizard.

use crate::workspace::{ProviderChoice, expand_directory};
use release_desk_core::project::ProjectName;

const BACKDROP_V_PADDING: f32 = 48.;
pub(super) const HEADER_HEIGHT: f32 = 40.;
pub(super) const FOOTER_HEIGHT: f32 = 52.;
const SAFETY_MARGIN: f32 = 8.;
pub(super) const MIN_BODY_MAX_HEIGHT: f32 = 160.;
pub(super) const MAX_BODY_MAX_HEIGHT: f32 = 480.;
pub(super) const MAX_TREE_FOLDER_CHARS: usize = 24;

/// Field-level validation results for Step 1 of the project wizard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StepOneValidation {
    pub name_error: Option<String>,
    pub directory_error: Option<&'static str>,
}

impl StepOneValidation {
    pub(super) fn is_valid(&self) -> bool {
        self.name_error.is_none() && self.directory_error.is_none()
    }
}

pub(super) fn validate_step_one(name_raw: &str, directory_raw: &str) -> StepOneValidation {
    let trimmed_name = name_raw.trim();
    let name_error = if trimmed_name.is_empty() {
        Some("Enter a project name to continue.".to_string())
    } else {
        ProjectName::new(trimmed_name)
            .err()
            .map(|error| format!("Invalid project name: {error}"))
    };

    let trimmed_dir = directory_raw.trim();
    let directory_error = if trimmed_dir.is_empty() {
        Some("Choose an existing folder on disk.")
    } else {
        let expanded = expand_directory(trimmed_dir);
        if !expanded.is_absolute() {
            Some("Enter a full path (starting with / or ~/), or use Choose…")
        } else if !expanded.is_dir() {
            Some("This folder does not exist. Choose an existing directory.")
        } else {
            None
        }
    };

    StepOneValidation {
        name_error,
        directory_error,
    }
}

/// Validates provider endpoints using the same rules as `WorkspaceProject::validate`.
pub(super) fn validate_endpoint(
    provider: ProviderChoice,
    raw_endpoint: &str,
) -> Option<&'static str> {
    if !provider.requires_endpoint() {
        return None;
    }
    let trimmed = raw_endpoint.trim();
    if trimmed.is_empty() {
        return Some(match provider {
            ProviderChoice::AwsCodeCommit => "Enter an AWS region, such as us-east-1.",
            ProviderChoice::AzureDevOps => {
                "Enter an Azure organization URL (https://dev.azure.com/your-org)."
            }
            ProviderChoice::Forgejo => "Enter a Forgejo server HTTPS URL.",
            ProviderChoice::Custom => "Enter a Gitea-compatible server HTTPS URL.",
            _ => "Enter a provider address.",
        });
    }

    if provider == ProviderChoice::AwsCodeCommit {
        let valid_region = trimmed
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            && !trimmed.starts_with('-')
            && !trimmed.ends_with('-');
        return (!valid_region).then_some("Enter a valid AWS region, such as us-east-1.");
    }

    let Ok(parsed) = url::Url::parse(trimmed) else {
        return Some("Enter a valid HTTPS provider URL.");
    };
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Some("Enter an HTTPS URL without credentials or query parameters.");
    }

    let path = parsed.path().trim_matches('/');
    match provider {
        ProviderChoice::AzureDevOps
            if parsed.host_str() != Some("dev.azure.com")
                || parsed.port().is_some()
                || path.is_empty()
                || path.contains('/') =>
        {
            Some("Enter an Azure organization URL, such as https://dev.azure.com/example.")
        }
        ProviderChoice::Forgejo | ProviderChoice::Custom if !path.is_empty() => {
            Some("Enter the Git server HTTPS origin without a path.")
        }
        _ => None,
    }
}

/// Computes a safe `max_h` for the scrollable sheet body so header and footer
/// never clip on short windows while keeping comfortable height on desktop.
pub(super) fn compute_body_max_height(viewport_height: f32) -> f32 {
    let available =
        viewport_height - BACKDROP_V_PADDING - HEADER_HEIGHT - FOOTER_HEIGHT - SAFETY_MARGIN;
    available.clamp(MIN_BODY_MAX_HEIGHT, MAX_BODY_MAX_HEIGHT)
}

/// Returns a display-safe folder label for the Flat vs Grouped tree preview cards.
pub(super) fn sanitize_tree_folder_name(raw_name: &str) -> String {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return "Project".to_string();
    }
    let count = trimmed.chars().count();
    if count <= MAX_TREE_FOLDER_CHARS {
        trimmed.to_string()
    } else {
        let shortened: String = trimmed.chars().take(MAX_TREE_FOLDER_CHARS - 1).collect();
        format!("{shortened}…")
    }
}
