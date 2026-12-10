use std::{
    fs,
    io::{self, Read, Write},
    os::unix::{net::UnixStream, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixListener,
};
use tokio_util::sync::CancellationToken;

use super::{Operation, ProjectProcesses};
use crate::{ToolStatus, tool_result::ToolFailure};

const MESSAGE_LIMIT: u64 = 512 * 1024;
const STARTUP: Duration = Duration::from_secs(3);
const IO_TIMEOUT: Duration = Duration::from_secs(13);
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize)]
struct Request {
    version: u8,
    session: String,
    workspace: PathBuf,
    operation: Operation,
}

pub(super) struct Client(pub PathBuf);

impl Client {
    fn connect(&self) -> io::Result<UnixStream> {
        let endpoint = self.0.join("endpoint");
        let connect = || {
            // The profile stores a pointer to a short socket path in a private directory.
            let path: PathBuf = serde_json::from_reader(fs::File::open(&endpoint)?)?;
            UnixStream::connect(path)
        };
        if let Ok(stream) = connect() {
            return Ok(stream);
        }
        fs::create_dir_all(&self.0)?;
        let launch = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.0.join("launch-lock"))?;
        let deadline = Instant::now() + STARTUP;
        loop {
            if let Ok(stream) = connect() {
                return Ok(stream);
            }
            if launch.try_lock().is_ok() {
                break;
            }
            if Instant::now() >= deadline {
                return Err(io::Error::other(
                    "Timed out waiting for the project command worker.",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if let Ok(stream) = connect() {
            return Ok(stream);
        }
        let mut child = Command::new(std::env::current_exe()?)
            .process_group(0)
            .arg("--project-command-worker")
            .arg(&self.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        loop {
            if let Ok(stream) = connect() {
                return Ok(stream);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::other(
                    "The project command worker did not become ready.",
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub(super) fn call(
        &self,
        session: &str,
        workspace: &Path,
        operation: Operation,
    ) -> Result<String, ToolFailure> {
        let mutating = operation.mutating();
        let data = serde_json::to_vec(&Request {
            version: 1,
            session: session.into(),
            workspace: workspace.into(),
            operation,
        })
        .map_err(|error| error.to_string())?;
        if data.len() as u64 >= MESSAGE_LIMIT {
            return Err("The project command request is too large.".into());
        }
        let mut stream = self
            .connect()
            .map_err(|error| ToolFailure::new(ToolStatus::Unavailable, error.to_string()))?;
        stream
            .set_read_timeout(Some(IO_TIMEOUT))
            .map_err(|error| error.to_string())?;
        stream
            .set_write_timeout(Some(IO_TIMEOUT))
            .map_err(|error| error.to_string())?;
        let send = || -> io::Result<Result<String, String>> {
            stream.write_all(&data)?;
            stream.shutdown(std::net::Shutdown::Write)?;
            let mut response = Vec::new();
            stream.take(MESSAGE_LIMIT).read_to_end(&mut response)?;
            Ok(serde_json::from_slice(&response)?)
        };
        send()
            .map_err(|error| {
                ToolFailure::new(
                    if mutating {
                        ToolStatus::OutcomeUnknown
                    } else {
                        ToolStatus::RetryableError
                    },
                    format!("Lost contact with the project command worker: {error}"),
                )
            })?
            .map_err(Into::into)
    }
}

pub(super) async fn serve(directory: PathBuf) -> io::Result<()> {
    // Restore only while holding the journal lease. A live worker is always reached
    // through its socket and never has its unfinished records reclassified.
    let manager = Arc::new(ProjectProcesses::open_local(directory.clone())?);
    let private = tempfile::Builder::new()
        .prefix("annacode-cmd-")
        .tempdir_in("/tmp")?;
    let socket = private.path().join("control");
    let listener = UnixListener::bind(&socket)?;
    let mut endpoint = tempfile::NamedTempFile::new_in(&directory)?;
    serde_json::to_writer(&mut endpoint, &socket)?;
    let path = directory.join("endpoint");
    endpoint.persist(&path)?;
    loop {
        match tokio::time::timeout(IDLE_TIMEOUT, listener.accept()).await {
            Ok(Ok((mut stream, _))) => {
                let manager = manager.clone();
                tokio::spawn(async move {
                    let operation = async {
                        let mut data = Vec::new();
                        (&mut stream)
                            .take(MESSAGE_LIMIT)
                            .read_to_end(&mut data)
                            .await?;
                        let request: Request = serde_json::from_slice(&data)?;
                        let response = if request.version == 1 {
                            manager
                                .execute_local(
                                    &request.session,
                                    &request.workspace,
                                    request.operation,
                                    &CancellationToken::new(),
                                )
                                .await
                                .map_err(|error| error.detail)
                        } else {
                            Err("Incompatible project command worker version.".into())
                        };
                        let body = serde_json::to_vec(&response)?;
                        stream.write_all(&body).await
                    };
                    let _ = tokio::time::timeout(IO_TIMEOUT, operation).await;
                });
            }
            Ok(Err(error)) => return Err(error),
            Err(_) if !manager.has_running_commands() => break,
            Err(_) => {}
        }
    }
    fs::remove_file(path)?;
    Ok(())
}
