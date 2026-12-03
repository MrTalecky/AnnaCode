use crate::AppState;
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::{
    collections::HashMap,
    io::{Read, Write},
    sync::Mutex,
};
use tauri::{ipc::Channel, State, WebviewWindow};

struct Terminal {
    owner: String,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct Terminals(Mutex<HashMap<String, Terminal>>);

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(2, 500),
        rows: rows.clamp(1, 200),
        pixel_width: 0,
        pixel_height: 0,
    }
}

#[tauri::command]
pub fn start_console(
    window: WebviewWindow,
    state: State<'_, AppState>,
    terminals: State<'_, Terminals>,
    session_id: String,
    id: String,
    cols: u16,
    rows: u16,
    output: Channel<Vec<u8>>,
) -> Result<(), String> {
    let root = {
        let store = state.store.lock().expect("sessions");
        let session = store.sessions.get(&session_id).ok_or("Unknown session")?;
        session.ensure_unarchived()?;
        session
            .working_path()
            .ok_or("Select a project first")?
            .to_owned()
    };
    let mut terminals = terminals.0.lock().expect("terminals");
    if terminals.contains_key(&id) || terminals.len() >= 8 {
        return Err("Console unavailable".into());
    }
    let (mut terminal, mut reader) = spawn_shell(&root, cols, rows)?;
    terminal.owner = window.label().to_owned();
    terminals.insert(id, terminal);
    std::thread::spawn(move || {
        let mut buf = [0; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || output.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
        let _ = output.send(Vec::new());
    });
    Ok(())
}

#[tauri::command]
pub fn console_input(
    terminals: State<'_, Terminals>,
    id: String,
    data: String,
) -> Result<(), String> {
    let mut guard = terminals.0.lock().expect("terminals");
    guard
        .get_mut(&id)
        .ok_or("Console closed")?
        .writer
        .write_all(data.as_bytes())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn resize_console(
    terminals: State<'_, Terminals>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let guard = terminals.0.lock().expect("terminals");
    guard
        .get(&id)
        .ok_or("Console closed")?
        .master
        .resize(size(cols, rows))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn close_console(terminals: State<'_, Terminals>, id: String) {
    terminals.0.lock().expect("terminals").remove(&id);
}

pub(super) fn close_for_window(terminals: &Terminals, owner: &str) {
    terminals.0.lock().expect("terminals").retain(|_, shell| shell.owner != owner);
}

fn spawn_shell(
    root: &std::path::Path,
    cols: u16,
    rows: u16,
) -> Result<(Terminal, Box<dyn Read + Send>), String> {
    let pty = native_pty_system()
        .openpty(size(cols, rows))
        .map_err(|e| e.to_string())?;
    let mut command =
        CommandBuilder::new(std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into()));
    command.cwd(root);
    command.env("TERM", "xterm-256color");
    let reader = pty.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pty.master.take_writer().map_err(|e| e.to_string())?;
    let child = pty
        .slave
        .spawn_command(command)
        .map_err(|e| e.to_string())?;
    Ok((
        Terminal {
            owner: String::new(),
            master: pty.master,
            writer,
            child,
        },
        reader,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_shell_uses_selected_directory_and_accepts_resize() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let (mut shell, mut reader) = spawn_shell(&root, 80, 24).unwrap();
        shell.master.resize(size(92, 35)).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = reader.read_to_end(&mut buffer);
            let _ = tx.send(String::from_utf8_lossy(&buffer).into_owned());
        });
        shell
            .writer
            .write_all(b"pwd -P; stty size; exit\n")
            .unwrap();
        let output = rx.recv_timeout(std::time::Duration::from_secs(12)).unwrap();
        assert!(output.contains(root.to_str().unwrap()), "{output}");
        assert!(output.contains("35 92"), "{output}");
    }
}
