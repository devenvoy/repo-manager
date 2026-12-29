use super::download::{
    GitHubAssetList, find_github_asset, gitlab_direct_url, redirect_keeps_gitlab_auth,
    safe_download_url, save_asset,
};
use super::fetch::{GitLabLink, GitLabRelease, fetch_gitlab_pages, gitlab_releases_url};
use super::local::{component, storage_component};
use super::shelf::{copy_verified, copy_verified_with_progress, ensure_project_dir};
use std::io::Read;

use super::*;
fn fixture_release(tag: &str) -> GitLabRelease {
    serde_json::from_value(serde_json::json!({
        "tag_name": tag, "description": null, "released_at": null,
        "assets": {"links": []}
    }))
    .unwrap()
}

#[test]
fn gitlab_private_download_checks_identity_and_direct_host() {
    let fixture = |direct: Option<&str>| GitLabLink {
        name: "asset.zip".into(),
        url: "https://storage.example/asset.zip".into(),
        direct_asset_url: direct.map(str::to_string),
    };
    let good = fixture(Some(
        "https://gitlab.com/group/repo/-/releases/v1/downloads/asset.zip",
    ));
    assert!(gitlab_direct_url(&[good], "asset.zip", "https://storage.example/asset.zip").is_ok());
    assert!(
        gitlab_direct_url(
            &[fixture(None)],
            "asset.zip",
            "https://storage.example/asset.zip"
        )
        .is_err()
    );
    assert!(
        gitlab_direct_url(
            &[fixture(Some("https://gitlab.com.evil.example/file"))],
            "asset.zip",
            "https://storage.example/asset.zip"
        )
        .is_err()
    );
    assert!(
        gitlab_direct_url(
            &[fixture(Some("https://gitlab.com/file"))],
            "asset.zip",
            "https://changed.example/file"
        )
        .is_err()
    );
    assert!(
        gitlab_direct_url(
            &[
                fixture(Some("https://gitlab.com/file")),
                fixture(Some("https://gitlab.com/file"))
            ],
            "asset.zip",
            "https://storage.example/asset.zip"
        )
        .is_err()
    );
}

#[test]
fn gitlab_redirect_never_restores_token_after_leaving_host() {
    let gitlab = reqwest::Url::parse("https://gitlab.com/file").unwrap();
    let other = reqwest::Url::parse("https://storage.example/file").unwrap();
    let bad_port = reqwest::Url::parse("https://gitlab.com:444/file").unwrap();
    assert!(redirect_keeps_gitlab_auth(true, &gitlab));
    assert!(!redirect_keeps_gitlab_auth(true, &other));
    assert!(!redirect_keeps_gitlab_auth(true, &bad_port));
    assert!(!redirect_keeps_gitlab_auth(false, &gitlab));
}

#[test]
fn gitlab_pagination_keeps_every_page_and_stops_after_short_page() {
    let mut pages = Vec::new();
    let releases = fetch_gitlab_pages(|page| {
        pages.push(page);
        Ok(if page == 1 {
            (0..100)
                .map(|i| fixture_release(&format!("v{i}")))
                .collect()
        } else {
            vec![fixture_release("last")]
        })
    })
    .unwrap();
    assert_eq!(pages, vec![1, 2]);
    assert_eq!(releases.len(), 101);
    assert_eq!(releases[100].tag_name, "last");
}

#[test]
fn gitlab_page_failure_is_not_reported_as_partial_success() {
    let result = fetch_gitlab_pages(|page| {
        if page == 1 {
            Ok((0..100).map(|_| fixture_release("v1")).collect())
        } else {
            Err("HTTP 429 on page 2".into())
        }
    });
    assert_eq!(result.unwrap_err(), "HTTP 429 on page 2");
}

#[test]
fn github_asset_selection_checks_identity_and_size() {
    let release: GitHubAssetList =
        serde_json::from_str(r#"{"assets":[{"id":42,"name":"app.zip","size":10}]}"#).unwrap();
    assert_eq!(
        find_github_asset(&release, "app.zip", Some(10)).unwrap(),
        42
    );
    assert!(find_github_asset(&release, "app.zip", Some(11)).is_err());
    assert!(find_github_asset(&release, "other.zip", None).is_err());
    let duplicate: GitHubAssetList = serde_json::from_str(
        r#"{"assets":[{"id":1,"name":"a","size":1},{"id":2,"name":"a","size":1}]}"#,
    )
    .unwrap();
    assert!(find_github_asset(&duplicate, "a", None).is_err());
    assert!(safe_download_url("http://example.com/file").is_err());
    assert!(safe_download_url("https://user:pass@example.com/file").is_err());
}

#[test]
fn asset_stream_checks_size_and_handles_unknown_size() {
    let mut output = Vec::new();
    copy_verified(&mut &b"asset data"[..], &mut output, Some(10)).unwrap();
    assert_eq!(output, b"asset data");
    let mut output = Vec::new();
    assert!(
        copy_verified(&mut &b"asset data"[..], &mut output, Some(11))
            .unwrap_err()
            .contains("size mismatch")
    );
    let mut oversized = Vec::new();
    assert!(
        copy_verified(&mut &b"asset data"[..], &mut oversized, Some(4))
            .unwrap_err()
            .contains("exceeded")
    );
    assert!(oversized.is_empty());
    copy_verified(&mut &b"asset data"[..], &mut Vec::new(), None).unwrap();
}

#[test]
fn asset_stream_reports_download_progress() {
    let bytes = vec![7u8; 140_000];
    let mut output = Vec::new();
    let mut updates = Vec::new();
    copy_verified_with_progress(
        &mut bytes.as_slice(),
        &mut output,
        Some(bytes.len() as u64),
        &mut |received, total| {
            updates.push((received, total));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(output, bytes);
    assert!(updates.len() > 1);
    assert!(updates.windows(2).all(|pair| pair[0].0 < pair[1].0));
    assert_eq!(
        updates.last(),
        Some(&(bytes.len() as u64, Some(bytes.len() as u64)))
    );
}

#[test]
fn local_release_file_is_reused_only_for_matching_release() {
    let project = tempfile::tempdir().unwrap();
    let path = save_asset(
        project.path(),
        "owner",
        "sample",
        "v1",
        "sample-v1.dmg",
        Some(4),
        &mut &b"test"[..],
    )
    .unwrap();
    assert_eq!(
        local_release_asset(
            project.path(),
            "owner",
            "sample",
            "v1",
            "sample-v1.dmg",
            Some(4)
        ),
        Some(path)
    );
    assert!(
        local_release_asset(
            project.path(),
            "owner",
            "sample",
            "v2",
            "sample-v1.dmg",
            Some(4)
        )
        .is_none()
    );
    assert!(
        local_release_asset(
            project.path(),
            "owner",
            "sample",
            "v1",
            "sample-v1.dmg",
            Some(5)
        )
        .is_none()
    );

    // Unmanifested file on the type shelf with a different filename prefix than repo name is still found offline.
    let shelf = project.path().join("Release Dmgs");
    std::fs::create_dir_all(&shelf).unwrap();
    let alt = shelf.join("artcraft-launcher-0.21.3.dmg");
    std::fs::write(&alt, b"abcde").unwrap();
    assert_eq!(
        local_release_asset(
            project.path(),
            "storytold",
            "craft-launcher",
            "v0.21.3",
            "artcraft-launcher-0.21.3.dmg",
            Some(5),
        ),
        Some(alt.canonicalize().unwrap())
    );
}

#[test]
fn asset_stream_reports_interrupted_reads() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("connection reset"))
        }
    }
    assert!(
        copy_verified(&mut Broken, &mut Vec::new(), None)
            .unwrap_err()
            .contains("connection reset")
    );
}

#[test]
fn rejects_insecure_or_credential_bearing_asset_urls() {
    let root = tempfile::tempdir().unwrap();
    for url in [
        "http://example.com/file",
        "https://user:pass@example.com/file",
    ] {
        let result = download_asset(root.path(), "o", "r", "v1", "file", url, None);
        assert!(result.is_err());
    }
    assert!(!root.path().join(".release-desk").exists());
}

#[test]
fn gitlab_project_path_is_url_encoded() {
    let url = gitlab_releases_url("group/subgroup", "project").unwrap();
    assert_eq!(
        url.as_str(),
        "https://gitlab.com/api/v4/projects/group%2Fsubgroup%2Fproject/releases"
    );
}
#[test]
fn gitlab_assets_have_unknown_size_and_prerelease_state() {
    let raw = r#"{"tag_name":"v1","description":"notes","released_at":"2025-01-01T00:00:00Z","assets":{"links":[{"name":"build.zip","url":"https://example.com/build.zip"}]}}"#;
    let release: WorkspaceRelease = serde_json::from_str::<GitLabRelease>(raw).unwrap().into();
    assert_eq!(release.is_prerelease, None);
    assert_eq!(release.assets[0].size, None);
    assert_eq!(release.assets[0].name, "build.zip");
}
#[test]
fn newer_release_requires_comparable_dates_and_an_older_local_file() {
    let root = tempfile::tempdir().unwrap();
    let asset = WorkspaceAsset {
        name: "app.zip".into(),
        download_url: "https://example.com/app.zip".into(),
        size: Some(2),
    };
    let make = |tag: &str, date: &str| WorkspaceRelease {
        tag_name: tag.into(),
        description: None,
        is_draft: false,
        is_prerelease: Some(false),
        published_at: Some(date.into()),
        assets: vec![asset.clone()],
    };
    let mut releases = vec![
        make("v1", "2025-01-01T00:00:00Z"),
        make("v2", "2025-02-01T00:00:00Z"),
    ];
    assert_eq!(
        newer_release_with_local_older(root.path(), "o", "r", &releases),
        None
    );
    let folder = root.path().join(".release-desk/installers/o/r/v1");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("app.zip"), b"ok").unwrap();
    assert_eq!(
        newer_release_with_local_older(root.path(), "o", "r", &releases),
        Some(("v2", "v1"))
    );
    releases[1].published_at = Some("xxxx-02-01T00:00:00Z".into());
    assert_eq!(
        newer_release_with_local_older(root.path(), "o", "r", &releases),
        None
    );
    releases[1].published_at = None;
    assert_eq!(
        newer_release_with_local_older(root.path(), "o", "r", &releases),
        None
    );
}

#[test]
fn namespaces_and_tags_are_encoded_without_collisions() {
    assert_eq!(
        storage_component("group/subgroup").unwrap(),
        "group%2Fsubgroup"
    );
    assert_eq!(
        storage_component("group%2Fsubgroup").unwrap(),
        "group%252Fsubgroup"
    );
    assert_eq!(storage_component("release/1").unwrap(), "release%2F1");
    assert!(storage_component("..").is_err());
    let root = tempfile::tempdir().unwrap();
    let folder = root
        .path()
        .join(".release-desk/installers/group%2Fsubgroup/repo/release%2F1");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("asset.zip"), b"ok").unwrap();
    assert_eq!(
        local_asset_state(
            root.path(),
            "group/subgroup",
            "repo",
            "release/1",
            "asset.zip",
            Some(2)
        ),
        LocalAssetState::SizeMatches
    );
}

#[test]
fn path_components_reject_traversal() {
    for name in ["", ".", "..", "a/b", "a\\b", "/tmp"] {
        assert!(component(name).is_err(), "{name}");
    }
    assert_eq!(component("v1.0-rc1").unwrap(), "v1.0-rc1");
}
#[test]
fn unsupported_provider_is_not_empty_success() {
    assert!(fetch_releases("bitbucket", "example", "repo", None).is_err());
}
#[cfg(unix)]
#[test]
fn symlink_cannot_create_download_folders_outside_project() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), root.path().join(".release-desk")).unwrap();
    let result = download_asset(
        root.path(),
        "owner",
        "repo",
        "v1",
        "file.bin",
        "https://example.com/file.bin",
        Some(0),
    );
    assert!(result.is_err());
    assert!(!outside.path().join("installers").exists());
}
#[cfg(unix)]
#[test]
fn type_shelf_rejects_symlink_outside_project() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), root.path().join("Release Dmgs")).unwrap();
    let result = ensure_project_dir(&root.path().canonicalize().unwrap(), &["Release Dmgs"]);
    assert!(result.is_err());
}
#[test]
fn local_state_reports_size_without_claiming_identity() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join(".release-desk/installers/o/r/v1");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.zip"), b"abc").unwrap();
    assert_eq!(
        local_asset_state(root.path(), "o", "r", "v1", "a.zip", Some(3)),
        LocalAssetState::SizeMatches
    );
    assert_eq!(
        local_asset_state(root.path(), "o", "r", "v1", "a.zip", Some(5)),
        LocalAssetState::SizeDiffers
    );
    assert_eq!(
        local_asset_state(root.path(), "o", "r", "v1", "missing", Some(3)),
        LocalAssetState::Missing
    );
}

#[test]
fn downloads_into_type_shelf_and_rotates_previous_build() {
    let root = tempfile::tempdir().unwrap();
    let canonical = root.path().canonicalize().unwrap();
    let shelf = canonical.join("Release Dmgs");
    let old = shelf.join("old");

    let first = save_asset(
        root.path(),
        "owner",
        "photocraft",
        "v1",
        "photocraft-1.0.dmg",
        Some(3),
        &mut &b"one"[..],
    )
    .unwrap();
    assert_eq!(first, shelf.join("photocraft-1.0.dmg"));
    assert_eq!(std::fs::read(&first).unwrap(), b"one");

    let second = save_asset(
        root.path(),
        "owner",
        "photocraft",
        "v2",
        "photocraft-2.0.dmg",
        Some(3),
        &mut &b"two"[..],
    )
    .unwrap();
    assert_eq!(second, shelf.join("photocraft-2.0.dmg"));
    assert_eq!(std::fs::read(&second).unwrap(), b"two");
    assert_eq!(
        std::fs::read(old.join("photocraft-1.0.dmg")).unwrap(),
        b"one"
    );

    save_asset(
        root.path(),
        "owner",
        "photocraft",
        "v2",
        "photocraft-2.0.dmg",
        Some(3),
        &mut &b"new"[..],
    )
    .unwrap();
    assert_eq!(std::fs::read(&second).unwrap(), b"new");
    assert_eq!(
        std::fs::read(old.join("photocraft-1.0.dmg")).unwrap(),
        b"one"
    );

    let third = save_asset(
        root.path(),
        "owner",
        "photocraft",
        "v3",
        "photocraft-3.0.dmg",
        Some(3),
        &mut &b"tri"[..],
    )
    .unwrap();
    assert_eq!(third, shelf.join("photocraft-3.0.dmg"));
    assert_eq!(
        std::fs::read(old.join("photocraft-2.0.dmg")).unwrap(),
        b"new"
    );
    assert!(!old.join("photocraft-1.0.dmg").exists());
}

#[test]
fn downloads_zip_into_its_own_shelf() {
    let root = tempfile::tempdir().unwrap();
    let path = save_asset(
        root.path(),
        "owner",
        "repo",
        "v1",
        "build.zip",
        Some(3),
        &mut &b"zip"[..],
    )
    .unwrap();
    assert_eq!(
        path,
        root.path()
            .canonicalize()
            .unwrap()
            .join("Release Zips/build.zip")
    );
    assert!(!root.path().join("Release Dmgs").exists());
    assert_eq!(
        local_archived_files(root.path(), "repo", "zip"),
        Vec::<(String, u64)>::new()
    );
}

#[test]
fn snapshot_release_lookup_does_not_assign_parent_app_to_similar_repo() {
    let root = tempfile::tempdir().unwrap();
    let snapshot = serde_json::json!({
        "org": "storytold", "generated": "2026-10-29T00:00:00Z",
        "repos": [{
            "name": "artcraft", "description": null,
            "url": "https://github.com/storytold/artcraft",
            "isPrivate": false, "isArchived": false,
            "releases": {"nodes": [{
                "name": "ArtCraft", "tagName": "v1", "description": "Release notes",
                "isDraft": false, "isPrerelease": false,
                "createdAt": "2026-10-29T00:00:00Z",
                "url": "https://github.com/storytold/artcraft/releases/tag/v1",
                "releaseAssets": {"nodes": []}
            }]}
        }]
    });
    std::fs::write(root.path().join("data.json"), snapshot.to_string()).unwrap();
    assert_eq!(
        load_snapshot_releases(root.path(), "artcraft")
            .unwrap()
            .len(),
        1
    );
    assert!(load_snapshot_releases(root.path(), "artcraftx").is_none());
    assert!(load_snapshot_releases(root.path(), "placeholder-artcraft").is_none());
}
