//! Unit tests for Project Setup wizard validation and viewport sizing helpers.

use super::validation::{
    MAX_BODY_MAX_HEIGHT, MAX_TREE_FOLDER_CHARS, MIN_BODY_MAX_HEIGHT, compute_body_max_height,
    sanitize_tree_folder_name, validate_endpoint, validate_step_one,
};
use crate::workspace::ProviderChoice;

#[test]
fn step_one_validation_reports_missing_name_and_invalid_directory() {
    let missing = validate_step_one("   ", "");
    assert!(!missing.is_valid());
    assert_eq!(
        missing.name_error.as_deref(),
        Some("Enter a project name to continue.")
    );
    assert_eq!(
        missing.directory_error,
        Some("Choose an existing folder on disk.")
    );

    let relative = validate_step_one("ArtCraft", "relative/path");
    assert!(!relative.is_valid());
    assert!(relative.name_error.is_none());
    assert_eq!(
        relative.directory_error,
        Some("Enter a full path (starting with / or ~/), or use Choose…")
    );

    let nonexistent = validate_step_one("ArtCraft", "/tmp/release-desk-does-not-exist-xyz");
    assert!(!nonexistent.is_valid());
    assert_eq!(
        nonexistent.directory_error,
        Some("This folder does not exist. Choose an existing directory.")
    );

    let valid = validate_step_one("ArtCraft", "/tmp");
    assert!(valid.is_valid());
    assert!(valid.name_error.is_none());
    assert!(valid.directory_error.is_none());
}

#[test]
fn endpoint_validation_matches_provider_rules() {
    assert_eq!(validate_endpoint(ProviderChoice::GitHub, ""), None);
    assert!(validate_endpoint(ProviderChoice::AzureDevOps, "").is_some());
    assert!(validate_endpoint(ProviderChoice::AzureDevOps, "http://dev.azure.com/org").is_some());
    assert!(validate_endpoint(ProviderChoice::AzureDevOps, "https://dev.azure.com/").is_some());
    assert_eq!(
        validate_endpoint(ProviderChoice::AzureDevOps, "https://dev.azure.com/my-org"),
        None
    );

    assert!(validate_endpoint(ProviderChoice::Forgejo, "https://git.example.com/sub").is_some());
    assert_eq!(
        validate_endpoint(ProviderChoice::Forgejo, "https://git.example.com"),
        None
    );
    assert!(
        validate_endpoint(ProviderChoice::Custom, "https://user:pass@git.example.com").is_some()
    );

    assert!(validate_endpoint(ProviderChoice::AwsCodeCommit, "").is_some());
    assert!(validate_endpoint(ProviderChoice::AwsCodeCommit, "US-EAST-1").is_some());
    assert!(validate_endpoint(ProviderChoice::AwsCodeCommit, "-us-east-1").is_some());
    assert_eq!(
        validate_endpoint(ProviderChoice::AwsCodeCommit, "us-east-1"),
        None
    );
}

#[test]
fn body_max_height_clamps_safely_for_small_and_large_windows() {
    assert_eq!(compute_body_max_height(240.), MIN_BODY_MAX_HEIGHT);
    assert_eq!(compute_body_max_height(500.), 352.);
    assert_eq!(compute_body_max_height(900.), MAX_BODY_MAX_HEIGHT);
}

#[test]
fn sanitize_tree_folder_name_handles_empty_and_long_names() {
    assert_eq!(sanitize_tree_folder_name(""), "Project");
    assert_eq!(sanitize_tree_folder_name("  ArtCraft  "), "ArtCraft");
    let long = "a".repeat(40);
    let sanitized = sanitize_tree_folder_name(&long);
    assert_eq!(sanitized.chars().count(), MAX_TREE_FOLDER_CHARS);
    assert!(sanitized.ends_with('…'));
}
