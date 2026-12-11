use tauri::{AppHandle, State};

use crate::AppState;

#[derive(serde::Serialize)]
pub(crate) struct InstalledApp {
    path: String,
    launch_error: Option<String>,
}

#[tauri::command]
pub(crate) async fn install_artifact_app(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    path: String,
) -> Result<InstalledApp, String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;

        let source = crate::library::artifact_file(&state, &project, &path)?;
        let folder = if app.config().identifier.ends_with(".latestqa") {
            "AnnaCode QA Apps"
        } else {
            "AnnaCode Apps"
        };
        let destination = app
            .path()
            .home_dir()
            .map_err(|error| error.to_string())?
            .join("Applications")
            .join(folder);
        tauri::async_runtime::spawn_blocking(move || macos::install(source, destination))
            .await
            .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, state, project, path);
        Err("Installing artifacts as apps is available on macOS.".into())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::{
        fs,
        io::Read,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process::Command,
    };

    use sha2::{Digest, Sha256};

    use super::InstalledApp;

    const RUNNER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/artifact-app"));
    const SANDBOX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>com.apple.security.app-sandbox</key><true/><key>com.apple.security.network.client</key><true/></dict></plist>"#;

    pub(super) fn install(source: PathBuf, directory: PathBuf) -> Result<InstalledApp, String> {
        let stem = source
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".webapp.html"))
            .ok_or("Only interactive web artifacts can be installed.")?;
        let title = title(stem);
        let html = read_html(&source)?;
        let bundle_id = format!(
            "com.mrtalecky.annacode.artifact.{}",
            &identity(&source)[..24]
        );
        fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        let staging = tempfile::Builder::new()
            .prefix(".install-")
            .tempdir_in(&directory)
            .map_err(|error| error.to_string())?;
        let filename = format!("{title}.app");
        let target = directory.join(&filename);
        if target.symlink_metadata().is_ok() {
            return Err(format!(
                "An app named {title} already exists in this folder. Move it before installing another copy."
            ));
        }
        let bundle = staging.path().join(filename);
        let resources = bundle.join("Contents/Resources");
        let binaries = bundle.join("Contents/MacOS");
        fs::create_dir_all(&resources)
            .and_then(|()| fs::create_dir_all(&binaries))
            .map_err(|error| error.to_string())?;
        let runner = binaries.join("ArtifactApp");
        fs::write(&runner, RUNNER)
            .and_then(|()| fs::set_permissions(&runner, fs::Permissions::from_mode(0o755)))
            .map_err(|error| error.to_string())?;
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>{title}</string>
<key>CFBundleDisplayName</key><string>{title}</string>
<key>CFBundleIdentifier</key><string>{bundle_id}</string>
<key>CFBundleExecutable</key><string>ArtifactApp</string>
<key>CFBundleIconFile</key><string>AppIcon.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>"#
        );
        fs::write(bundle.join("Contents/Info.plist"), plist).map_err(|error| error.to_string())?;
        fs::write(
            resources.join("artifact.html"),
            format!("{}{html}", crate::live_browser::ARTIFACT_CSP),
        )
        .map_err(|error| error.to_string())?;
        run(
            Command::new(&runner)
                .arg("--icon")
                .arg(&title)
                .arg(resources.join("AppIcon.icns")),
            "Couldn’t create the app icon",
        )?;
        let entitlements = staging.path().join("Sandbox.plist");
        fs::write(&entitlements, SANDBOX).map_err(|error| error.to_string())?;
        run(
            Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-", "--entitlements"])
                .arg(entitlements)
                .arg(&bundle),
            "Couldn’t sign the offline app",
        )?;
        run(
            Command::new("/usr/bin/codesign")
                .args(["--verify", "--strict"])
                .arg(&bundle),
            "Couldn’t verify the app signature",
        )?;
        publish(&bundle, &target)?;
        let launch_error = run(
            Command::new("/usr/bin/open").arg(&target),
            "Couldn’t open the installed app",
        )
        .err();
        Ok(InstalledApp {
            path: target.to_string_lossy().into_owned(),
            launch_error,
        })
    }

    fn publish(bundle: &Path, target: &Path) -> Result<(), String> {
        use std::{
            ffi::CString,
            io,
            os::raw::{c_char, c_int, c_uint},
        };

        unsafe extern "C" {
            fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
        }
        // Darwin's RENAME_EXCL fails atomically if anything already exists at the target.
        const RENAME_EXCL: c_uint = 0x0000_0004;
        let from = CString::new(bundle.as_os_str().as_encoded_bytes())
            .map_err(|error| error.to_string())?;
        let to = CString::new(target.as_os_str().as_encoded_bytes())
            .map_err(|error| error.to_string())?;
        if unsafe { renamex_np(from.as_ptr(), to.as_ptr(), RENAME_EXCL) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::AlreadyExists {
            Err("An app with this name already exists. It was kept.".into())
        } else {
            Err(error.to_string())
        }
    }

    fn title(stem: &str) -> String {
        let clean: String = stem
            .chars()
            .take(80)
            .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
            .collect();
        let words = clean
            .split_whitespace()
            .map(|word| {
                let mut letters = word.chars();
                letters
                    .next()
                    .into_iter()
                    .flat_map(char::to_uppercase)
                    .chain(letters)
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(" ");
        if words.is_empty() {
            "AnnaCode Artifact".into()
        } else {
            words
        }
    }

    fn identity(path: &Path) -> String {
        format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()))
    }

    fn read_html(source: &Path) -> Result<String, String> {
        let mut bytes = Vec::new();
        let limit = harness_core::MAX_WEB_ARTIFACT_BYTES;
        fs::File::open(source)
            .and_then(|file| file.take(limit as u64 + 1).read_to_end(&mut bytes))
            .map_err(|error| error.to_string())?;
        if bytes.is_empty() || bytes.len() > limit {
            return Err("This artifact is empty or too large to install.".into());
        }
        String::from_utf8(bytes).map_err(|_| "The artifact is not valid UTF-8.".into())
    }

    fn run(command: &mut Command, message: &str) -> Result<(), String> {
        let result = command
            .output()
            .map_err(|error| format!("{message}. {error}"))?;
        if !result.status.success() {
            return Err(format!(
                "{message}. {}",
                String::from_utf8_lossy(&result.stderr).trim()
            ));
        }
        Ok(())
    }
}
