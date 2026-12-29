use super::*;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("git installed");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
    )
}

#[test]
fn fingerprint_hits_when_unchanged_and_misses_on_commit_not_worktree_edit() {
    let dir = crate::tests_fixture_temp_dir("fp-loose");
    let (ok, _) = git(&dir, &["init", "-b", "main"]);
    assert!(ok);
    git(&dir, &["config", "user.email", "t@example.invalid"]);
    git(&dir, &["config", "user.name", "Tester"]);
    fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-m", "c1"]);

    let fp1 = RepoFingerprint::capture(&dir, "main").expect("fingerprint");
    assert!(!fp1.is_reftable);
    assert_eq!(fp1.branch.as_deref(), Some("main"));

    // Worktree-only edit must NOT alter ref fingerprint.
    fs::write(dir.join("a.txt"), "dirty\n").unwrap();
    let fp_dirty = RepoFingerprint::capture(&dir, "main").unwrap();
    assert_eq!(fp1, fp_dirty);

    // New commit MUST invalidate fingerprint.
    std::thread::sleep(std::time::Duration::from_millis(10));
    git(&dir, &["add", "a.txt"]);
    git(&dir, &["commit", "-m", "c2"]);
    let fp2 = RepoFingerprint::capture(&dir, "main").unwrap();
    assert_ne!(fp1, fp2);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fingerprint_supports_git_file_worktree() {
    let root = crate::tests_fixture_temp_dir("fp-worktree");
    let main_repo = root.join("main");
    let wt_repo = root.join("wt");
    fs::create_dir_all(&main_repo).unwrap();
    git(&main_repo, &["init", "-b", "main"]);
    git(&main_repo, &["config", "user.email", "t@example.invalid"]);
    git(&main_repo, &["config", "user.name", "Tester"]);
    fs::write(main_repo.join("f.txt"), "1\n").unwrap();
    git(&main_repo, &["add", "f.txt"]);
    git(&main_repo, &["commit", "-m", "init"]);
    let (ok, _) = git(
        &main_repo,
        &["worktree", "add", "-b", "feat", wt_repo.to_str().unwrap()],
    );
    assert!(ok);

    assert!(wt_repo.join(".git").is_file(), "worktree uses .git file");
    let fp1 = RepoFingerprint::capture(&wt_repo, "main").expect("worktree fingerprint");
    assert_eq!(fp1.branch.as_deref(), Some("feat"));
    assert_eq!(fp1, RepoFingerprint::capture(&wt_repo, "main").unwrap());

    std::thread::sleep(std::time::Duration::from_millis(10));
    fs::write(wt_repo.join("f.txt"), "2\n").unwrap();
    git(&wt_repo, &["add", "f.txt"]);
    git(&wt_repo, &["commit", "-m", "wt commit"]);
    let fp2 = RepoFingerprint::capture(&wt_repo, "main").unwrap();
    assert_ne!(fp1, fp2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn fingerprint_supports_reftable_storage() {
    let dir = crate::tests_fixture_temp_dir("fp-reftable");
    let (ok, _) = git(&dir, &["init", "--ref-format=reftable", "-b", "main"]);
    if !ok {
        // Skip cleanly on older git binaries without reftable support.
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    git(&dir, &["config", "user.email", "t@example.invalid"]);
    git(&dir, &["config", "user.name", "Tester"]);
    fs::write(dir.join("r.txt"), "1\n").unwrap();
    git(&dir, &["add", "r.txt"]);
    git(&dir, &["commit", "-m", "init"]);

    let fp1 = RepoFingerprint::capture(&dir, "main").expect("reftable fingerprint");
    assert!(fp1.is_reftable);
    assert!(fp1.reftable_tables_stamp.is_some());
    assert_eq!(fp1, RepoFingerprint::capture(&dir, "main").unwrap());

    std::thread::sleep(std::time::Duration::from_millis(10));
    fs::write(dir.join("r.txt"), "2\n").unwrap();
    git(&dir, &["add", "r.txt"]);
    git(&dir, &["commit", "-m", "second"]);
    let fp2 = RepoFingerprint::capture(&dir, "main").unwrap();
    assert_ne!(fp1, fp2);

    let _ = fs::remove_dir_all(&dir);
}
