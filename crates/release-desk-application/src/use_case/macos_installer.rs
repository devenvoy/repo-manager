//! Headless macOS DMG application installer and launcher engine.
//!
//! Executes automated 1-click mounting, verification, extraction to `~/Applications`,
//! and unmounting of release disk images.

use release_desk_core::error::DomainError;
use std::fs;
use std::path::Component;
use std::path::{Path, PathBuf};

/// Abstract port for mounting and unmounting disk images (`.dmg`).
pub trait DiskImagePort: Send + Sync {
    /// Attach the disk image read-only without opening a Finder window, returning its mount point.
    fn attach(&self, dmg_path: &Path) -> Result<PathBuf, DomainError>;

    /// Detach and eject the mounted volume.
    fn detach(&self, mount_point: &Path) -> Result<(), DomainError>;
}

/// System adapter that executes native macOS `hdiutil` commands.
#[derive(Clone, Debug, Default)]
pub struct HdiutilAdapter;

impl DiskImagePort for HdiutilAdapter {
    fn attach(&self, dmg_path: &Path) -> Result<PathBuf, DomainError> {
        let output = std::process::Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-readonly", "-plist"])
            .arg(dmg_path)
            .output()
            .map_err(|e| DomainError::PortFailure {
                port: "hdiutil",
                message: format!("cannot execute hdiutil attach: {e}"),
            })?;

        if !output.status.success() {
            return Err(DomainError::PortFailure {
                port: "hdiutil",
                message: format!(
                    "hdiutil attach failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                ),
            });
        }

        // Parse plist output to find mount-point
        let out_str = String::from_utf8_lossy(&output.stdout);
        if let Some(pos) = out_str.find("<key>mount-point</key>") {
            let after = &out_str[pos..];
            if let (Some(s_start), Some(s_end)) = (after.find("<string>"), after.find("</string>"))
            {
                let mnt = &after[s_start + 8..s_end];
                return Ok(PathBuf::from(mnt.trim()));
            }
        }

        // Fallback guess: /Volumes/<dmg_stem>
        let stem = dmg_path.file_stem().unwrap_or_default().to_string_lossy();
        Ok(PathBuf::from(format!("/Volumes/{stem}")))
    }

    fn detach(&self, mount_point: &Path) -> Result<(), DomainError> {
        let output = std::process::Command::new("hdiutil")
            .args(["detach", "-force"])
            .arg(mount_point)
            .output()
            .map_err(|e| DomainError::PortFailure {
                port: "hdiutil",
                message: format!("cannot execute hdiutil detach: {e}"),
            })?;

        if !output.status.success() {
            return Err(DomainError::PortFailure {
                port: "hdiutil",
                message: format!(
                    "hdiutil detach failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                ),
            });
        }

        Ok(())
    }
}

/// Execution steps reported during the installation process.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InstallStep {
    VerifyingAsset,
    MountingDiskImage,
    CopyingBundle { bundle_name: String },
    UnmountingDiskImage,
    Completed { installed_path: PathBuf },
}

/// Coordinates the end-to-end installation of a macOS application from a DMG asset.
pub struct InstallMacOsAppUseCase<D: DiskImagePort> {
    disk_image: D,
    applications_dir: PathBuf,
}

impl<D: DiskImagePort> InstallMacOsAppUseCase<D> {
    pub fn new(disk_image: D, applications_dir: PathBuf) -> Self {
        Self {
            disk_image,
            applications_dir,
        }
    }

    /// Install the `.app` bundle from `dmg_path` into `applications_dir`.
    pub fn install_from_dmg(
        &self,
        dmg_path: &Path,
        expected_app_name: &str,
    ) -> Result<PathBuf, DomainError> {
        if !dmg_path.exists() {
            return Err(DomainError::NotFound {
                entity: "DMG asset",
                id: dmg_path.display().to_string(),
            });
        }

        // 1. Mount disk image
        let mount_point = self.disk_image.attach(dmg_path)?;

        // Guard unmount with RAII or deferred cleanup
        let result = self.extract_and_copy(&mount_point, expected_app_name);

        // 2. Unmount disk image
        let detach_res = self.disk_image.detach(&mount_point);

        // Check outcomes
        let installed_path = result?;
        detach_res?;

        Ok(installed_path)
    }

    fn extract_and_copy(
        &self,
        mount_point: &Path,
        expected_app_name: &str,
    ) -> Result<PathBuf, DomainError> {
        let app_bundle_name = if expected_app_name.ends_with(".app") {
            expected_app_name.to_string()
        } else {
            format!("{expected_app_name}.app")
        };
        if Path::new(&app_bundle_name).components().count() != 1
            || !Path::new(&app_bundle_name)
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(DomainError::PortFailure {
                port: "Installer",
                message: "invalid application bundle name".into(),
            });
        }

        let source_app = resolve_bundle_in_mount(mount_point, &app_bundle_name)?;
        let source_inside_mount = mount_point
            .canonicalize()
            .ok()
            .zip(source_app.canonicalize().ok())
            .is_some_and(|(root, source)| source.starts_with(root) && source.is_dir());
        if !source_inside_mount {
            return Err(DomainError::PortFailure {
                port: "Installer",
                message: format!(
                    "bundle {app_bundle_name} not found in mounted volume {}",
                    mount_point.display()
                ),
            });
        }

        // Ensure applications directory exists
        fs::create_dir_all(&self.applications_dir).map_err(|e| DomainError::PortFailure {
            port: "Installer",
            message: format!("cannot create target applications dir: {e}"),
        })?;

        let destination = self.applications_dir.join(&app_bundle_name);
        if fs::symlink_metadata(&destination)
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return Err(DomainError::PortFailure {
                port: "Installer",
                message: "installed app path is a symbolic link".into(),
            });
        }

        // Prepare the new bundle before touching an installed version.
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let staging = self.applications_dir.join(format!(
            ".{app_bundle_name}.stage-{}-{nonce}",
            std::process::id()
        ));
        let backup = self.applications_dir.join(format!(
            ".{app_bundle_name}.backup-{}-{nonce}",
            std::process::id()
        ));
        if let Err(error) = copy_dir_all(&source_app, &staging) {
            let _ = fs::remove_dir_all(&staging);
            return Err(DomainError::PortFailure {
                port: "Installer",
                message: format!("cannot stage app bundle: {error}"),
            });
        }
        let had_previous = destination.exists();
        if had_previous {
            if let Err(error) = fs::rename(&destination, &backup) {
                let _ = fs::remove_dir_all(&staging);
                return Err(DomainError::PortFailure {
                    port: "Installer",
                    message: format!("cannot preserve previous app bundle: {error}"),
                });
            }
        }
        if let Err(error) = fs::rename(&staging, &destination) {
            if had_previous {
                let _ = fs::rename(&backup, &destination);
            }
            let _ = fs::remove_dir_all(&staging);
            return Err(DomainError::PortFailure {
                port: "Installer",
                message: format!("cannot activate new app bundle: {error}"),
            });
        }
        if had_previous {
            let _ = fs::remove_dir_all(&backup);
        }

        Ok(destination)
    }

    /// Launch installed application using system `open` command.
    pub fn launch_installed_app(&self, app_path: &Path) -> Result<(), DomainError> {
        #[cfg(target_os = "macos")]
        {
            let status = std::process::Command::new("open")
                .arg(app_path)
                .status()
                .map_err(|e| DomainError::PortFailure {
                    port: "Launcher",
                    message: format!("cannot execute open command: {e}"),
                })?;

            if !status.success() {
                return Err(DomainError::PortFailure {
                    port: "Launcher",
                    message: format!("failed to launch app at {}", app_path.display()),
                });
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            let _ = app_path;
        }

        Ok(())
    }
}

fn resolve_bundle_in_mount(
    mount_point: &Path,
    expected_bundle_name: &str,
) -> Result<PathBuf, DomainError> {
    let exact = mount_point.join(expected_bundle_name);
    if exact.exists() {
        return Ok(exact);
    }
    if let Ok(entries) = fs::read_dir(mount_point) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name
                .to_string_lossy()
                .eq_ignore_ascii_case(expected_bundle_name)
                && entry.file_type().is_ok_and(|ty| ty.is_dir())
            {
                return Ok(entry.path());
            }
        }
    }
    Err(DomainError::PortFailure {
        port: "Installer",
        message: format!(
            "bundle {expected_bundle_name} not found in mounted volume {}",
            mount_point.display()
        ),
    })
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            copy_symlink(&src_path, &dst_path)?;
        } else if ty.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

fn copy_symlink(src: &Path, dst: &Path) -> std::io::Result<()> {
    let target = fs::read_link(src)?;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&target, dst)
    }
    #[cfg(windows)]
    {
        if src.is_dir() {
            std::os::windows::fs::symlink_dir(&target, dst)
        } else {
            std::os::windows::fs::symlink_file(&target, dst)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct MockDiskImage {
        mount_point: PathBuf,
        detached: Arc<AtomicBool>,
    }

    impl DiskImagePort for MockDiskImage {
        fn attach(&self, _dmg_path: &Path) -> Result<PathBuf, DomainError> {
            Ok(self.mount_point.clone())
        }

        fn detach(&self, _mount_point: &Path) -> Result<(), DomainError> {
            self.detached.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn test_headless_dmg_install_flow() {
        let temp = tempfile::tempdir().unwrap();
        let dmg_file = temp.path().join("PhotoCraft-v2.4.0.dmg");
        fs::write(&dmg_file, b"fake dmg content").unwrap();

        let fake_mount = temp.path().join("fake_volume");
        let fake_app = fake_mount.join("PhotoCraft.app/Contents");
        fs::create_dir_all(&fake_app).unwrap();
        fs::write(fake_app.join("Info.plist"), b"<xml>version</xml>").unwrap();

        let apps_dir = temp.path().join("Applications");
        let detached_flag = Arc::new(AtomicBool::new(false));

        let disk_port = MockDiskImage {
            mount_point: fake_mount,
            detached: detached_flag.clone(),
        };

        let use_case = InstallMacOsAppUseCase::new(disk_port, apps_dir.clone());
        let installed = use_case
            .install_from_dmg(&dmg_file, "PhotoCraft")
            .expect("install successful");

        assert_eq!(installed, apps_dir.join("PhotoCraft.app"));
        assert!(installed.exists());
        assert!(installed.join("Contents/Info.plist").exists());
        assert!(
            detached_flag.load(Ordering::SeqCst),
            "disk image was detached"
        );
    }

    #[cfg(unix)]
    #[test]
    fn install_from_dmg_preserves_framework_symlinks_and_matches_case_insensitively() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let dmg_file = temp.path().join("OpenIDEA_0.1.63_aarch64.dmg");
        fs::write(&dmg_file, b"fake dmg content").unwrap();

        let fake_mount = temp.path().join("fake_volume");
        let framework = fake_mount.join("OpenIDEA.app/Contents/Frameworks/DockTile.framework");
        let version_a = framework.join("Versions/A/Resources");
        fs::create_dir_all(&version_a).unwrap();
        fs::write(version_a.join("Info.plist"), b"framework-info").unwrap();
        fs::write(framework.join("Versions/A/DockTile"), b"binary").unwrap();
        symlink("A", framework.join("Versions/Current")).unwrap();
        symlink("Versions/Current/Resources", framework.join("Resources")).unwrap();
        symlink("Versions/Current/DockTile", framework.join("DockTile")).unwrap();

        let apps_dir = temp.path().join("Applications");
        let old_app = apps_dir.join("openidea.app/Contents");
        fs::create_dir_all(&old_app).unwrap();
        fs::write(old_app.join("Info.plist"), b"old-version").unwrap();

        let detached_flag = Arc::new(AtomicBool::new(false));
        let use_case = InstallMacOsAppUseCase::new(
            MockDiskImage {
                mount_point: fake_mount,
                detached: detached_flag.clone(),
            },
            apps_dir.clone(),
        );
        let installed = use_case
            .install_from_dmg(&dmg_file, "openidea.app")
            .expect("update with framework symlinks should succeed");

        let installed_fw = installed.join("Contents/Frameworks/DockTile.framework");
        assert_eq!(
            fs::read_link(installed_fw.join("Versions/Current")).unwrap(),
            PathBuf::from("A")
        );
        assert_eq!(
            fs::read_link(installed_fw.join("Resources")).unwrap(),
            PathBuf::from("Versions/Current/Resources")
        );
        assert_eq!(
            fs::read_link(installed_fw.join("DockTile")).unwrap(),
            PathBuf::from("Versions/Current/DockTile")
        );
        assert_eq!(
            fs::read(installed_fw.join("Resources/Info.plist")).unwrap(),
            b"framework-info"
        );
        assert!(detached_flag.load(Ordering::SeqCst));
    }
}
