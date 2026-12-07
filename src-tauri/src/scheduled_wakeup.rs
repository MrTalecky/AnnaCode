use std::{collections::BTreeSet, io::Write, path::Path, process::Command, sync::Mutex};

use serde::Deserialize;

const LABEL: &str = "com.mrtalecky.agentharness.scheduled-wakeup";
static UPDATE: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct CalendarTime {
    day: i8,
    hour: u8,
    minute: u8,
}

#[tauri::command]
pub(super) async fn set_scheduled_wakeups(
    app: tauri::AppHandle,
    times: Vec<CalendarTime>,
) -> Result<(), String> {
    use tauri::Manager;
    let home = app.path().home_dir().map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || update(&home, times))
        .await
        .map_err(|error| error.to_string())?
}

fn update(home: &Path, times: Vec<CalendarTime>) -> Result<(), String> {
    let _operation = UPDATE
        .lock()
        .map_err(|_| "Could not update the calendar wakeups.")?;
    if times.len() > 256
        || times
            .iter()
            .any(|time| !(-1..=6).contains(&time.day) || time.hour >= 24 || time.minute >= 60)
    {
        return Err("Invalid scheduled wakeup times.".into());
    }
    let file = home
        .join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist"));
    let previous = match std::fs::read(&file) {
        Ok(contents) => Some(contents),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    if times.is_empty() && previous.is_none() {
        return Ok(());
    }
    let uid = output(Command::new("/usr/bin/id").arg("-u"))?;
    let domain = format!("gui/{}", uid.trim());
    let service = format!("{domain}/{LABEL}");
    let loaded = Command::new("/bin/launchctl")
        .args(["print", &service])
        .output()
        .map_err(|error| error.to_string())?
        .status
        .success();
    if times.is_empty() {
        if loaded {
            output(Command::new("/bin/launchctl").args(["bootout", &service]))?;
        }
        return std::fs::remove_file(file).map_err(|error| error.to_string());
    }
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let bundle = executable
        .ancestors()
        .nth(3)
        .filter(|root| root.extension().is_some_and(|ext| ext == "app"))
        .ok_or("Calendar wakeups require an installed AnnaCode .app bundle.")?;
    let bundle = bundle.to_str().ok_or("Unsupported app path.")?;
    let xml = calendar_plist(bundle, &times);
    if loaded && previous.as_deref() == Some(xml.as_bytes()) {
        return Ok(());
    }
    if loaded {
        output(Command::new("/bin/launchctl").args(["bootout", &service]))?;
    }
    let install = write(&file, xml.as_bytes()).and_then(|()| {
        output(
            Command::new("/bin/launchctl")
                .args(["bootstrap", &domain])
                .arg(&file),
        )
        .map(|_| ())
    });
    if let Err(error) = install {
        let restored = if let Some(previous) = previous {
            write(&file, &previous).and_then(|()| {
                if loaded {
                    output(
                        Command::new("/bin/launchctl")
                            .args(["bootstrap", &domain])
                            .arg(&file),
                    )?;
                }
                Ok(())
            })
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|error| error.to_string())
        } else {
            Ok(())
        };
        return Err(match restored {
            Ok(()) => error,
            Err(restore_error) => format!(
                "{error} Previous wakeup configuration could not be restored: {restore_error}"
            ),
        });
    }
    Ok(())
}

fn write(path: &Path, contents: &[u8]) -> Result<(), String> {
    let directory = path.parent().ok_or("Missing LaunchAgents directory.")?;
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let mut temporary =
        tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    temporary
        .write_all(contents)
        .map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    temporary.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}

fn output(command: &mut Command) -> Result<String, String> {
    let result = command.output().map_err(|error| error.to_string())?;
    if result.status.success() {
        Ok(String::from_utf8_lossy(&result.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&result.stderr).trim().to_owned())
    }
}

fn calendar_plist(bundle: &str, times: &[CalendarTime]) -> String {
    let path = bundle
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let entries = times.iter().copied().collect::<BTreeSet<_>>().into_iter().map(|time| {
        let weekday = if time.day >= 0 { format!("<key>Weekday</key><integer>{}</integer>", time.day) } else { String::new() };
        format!("<dict>{weekday}<key>Hour</key><integer>{}</integer><key>Minute</key><integer>{}</integer></dict>", time.hour, time.minute)
    }).collect::<String>();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
        <key>Label</key><string>{LABEL}</string>\
        <key>ProgramArguments</key><array><string>/usr/bin/open</string><string>-g</string><string>-j</string><string>-a</string><string>{path}</string></array>\
        <key>StartCalendarInterval</key><array>{entries}</array></dict></plist>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakeup_plist_is_valid_and_does_not_duplicate_calendar_entries() {
        let time = CalendarTime {
            day: 1,
            hour: 8,
            minute: 5,
        };
        let xml = calendar_plist(
            "/Applications/Anna & Code.app",
            &[time, time, CalendarTime { day: -1, ..time }],
        );
        assert_eq!(xml.matches("<key>Weekday</key>").count(), 1);
        assert_eq!(xml.matches("<key>Hour</key>").count(), 2);
        assert!(xml.contains("Anna &amp; Code.app"));
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("schedule.plist");
        write(&file, xml.as_bytes()).unwrap();
        output(Command::new("/usr/bin/plutil").arg("-lint").arg(file)).unwrap();
    }
}
