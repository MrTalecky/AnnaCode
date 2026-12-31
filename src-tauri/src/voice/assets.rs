use super::*;
use std::io::Read;
use tokio_util::sync::CancellationToken;

pub(super) struct Asset {
    name: &'static str,
    url: &'static str,
    size: u64,
    sha: &'static str,
}

macro_rules! pack {
    ($name:literal,$size:literal,$sha:literal) => {
        Asset {
            name: $name,
            url: concat!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/", $name),
            size: $size,
            sha: $sha,
        }
    };
}

pub(super) const ASR: Asset = pack!(
    "en-ru-uk.tzf.gz",
    33400935,
    "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"
);
pub(super) const VAD: Asset = pack!(
    "silero_vad.onnx.gz",
    1936861,
    "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"
);
pub(super) const LID: Asset = pack!(
    "tinylid.bin.gz",
    3877996,
    "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876"
);
const WHISPER: Asset = Asset {
    name: MODEL_FILE,
    url: MODEL_URL,
    size: MODEL_SIZE,
    sha: MODEL_SHA256,
};

impl Engine {
    pub(super) fn assets(self, language: Language) -> &'static [Asset] {
        match (self, language) {
            (Self::Whisper, _) => &[WHISPER],
            (Self::Tiny, Language::Auto) => &[ASR, VAD, LID],
            (Self::Tiny, _) => &[ASR, VAD],
        }
    }
}

impl Asset {
    pub(super) fn unpack(&self, dir: &Path) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        std::fs::File::open(dir.join(self.name))
            .and_then(|f| f.take(self.size + 1).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 != self.size || format!("{:x}", Sha256::digest(&bytes)) != self.sha {
            return Err(format!(
                "{} failed verification. Retry the model download.",
                self.name
            ));
        }
        let mut model = Vec::new();
        flate2::read::GzDecoder::new(bytes.as_slice())
            .read_to_end(&mut model)
            .map_err(|e| e.to_string())?;
        Ok(model)
    }

    async fn installed(&self, dir: &Path) -> bool {
        let path = dir.join(self.name);
        if !tokio::fs::metadata(&path)
            .await
            .is_ok_and(|m| m.is_file() && m.len() == self.size)
        {
            return false;
        }
        // Retain Whisper's existing startup path. TinyASR reads only authenticated bytes.
        self.name == MODEL_FILE
            || tokio::fs::read(path)
                .await
                .is_ok_and(|data| format!("{:x}", Sha256::digest(data)) == self.sha)
    }
}

pub(super) async fn ready(dir: &Path, engine: Engine, language: Language) -> bool {
    for file in engine.assets(language) {
        if !file.installed(dir).await {
            return false;
        }
    }
    true
}

#[derive(Default)]
pub(super) struct Downloads(Mutex<Option<(String, CancellationToken)>>);

impl Downloads {
    pub(super) fn cancel(&self, id: &str) {
        let mut active = self.0.lock().unwrap();
        if active.as_ref().is_some_and(|(current, _)| current == id) {
            active.take().unwrap().1.cancel();
        }
    }

    pub(super) async fn run(
        &self,
        dir: &Path,
        id: String,
        assets: &[Asset],
        progress: Channel<f32>,
    ) -> Result<(), String> {
        let token = CancellationToken::new();
        {
            let mut active = self.0.lock().unwrap();
            if active.is_some() {
                return Err("A voice model is already downloading.".into());
            }
            *active = Some((id.clone(), token.clone()));
        }
        let result = tokio::select! {
            biased;
            _ = token.cancelled() => Err("Download canceled.".to_owned()),
            result = download(dir, assets, progress, &token) => result,
        };
        self.cancel(&id);
        result
    }
}

async fn download(
    dir: &Path,
    assets: &[Asset],
    progress: Channel<f32>,
    token: &CancellationToken,
) -> Result<(), String> {
    progress.send(0.).map_err(|e| e.to_string())?;
    let total = assets.iter().map(|a| a.size).sum::<u64>();
    let mut done = 0;
    for file in assets {
        if token.is_cancelled() {
            return Err("Download canceled.".into());
        }
        if !file.installed(dir).await {
            install(dir, file, token, |bytes| {
                let _ = progress.send((done + bytes) as f32 / total as f32);
            })
            .await?;
        }
        done += file.size;
    }
    let _ = progress.send(1.);
    Ok(())
}
async fn install(
    directory: &Path,
    asset: &Asset,
    token: &CancellationToken,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| error.to_string())?;
    let temporary =
        tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    let file = temporary.reopen().map_err(|error| error.to_string())?;
    let mut file = tokio::fs::File::from_std(file);
    let mut response = reqwest::Client::builder()
        .timeout(Duration::from_secs(900))
        .build()
        .map_err(|error| error.to_string())?
        .get(asset.url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| format!("Speech model download failed: {error}"))?;
    let mut sha = Sha256::new();
    let mut bytes = 0;
    let mut percentage = 0;
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        bytes += chunk.len() as u64;
        if bytes > asset.size {
            return Err("The downloaded speech model has an unexpected size.".into());
        }
        sha.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| error.to_string())?;
        let next = bytes * 100 / asset.size;
        if next > percentage {
            percentage = next;
            progress(bytes);
        }
    }
    file.flush().await.map_err(|error| error.to_string())?;
    drop(file);
    if bytes != asset.size || format!("{:x}", sha.finalize()) != asset.sha {
        return Err(
            "The speech model failed its integrity check. Try downloading it again.".into(),
        );
    }
    if token.is_cancelled() {
        return Err("Download canceled.".into());
    }
    temporary
        .persist(directory.join(asset.name))
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_during_first_asset_releases_download_and_removes_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = Downloads::default();
        tauri::async_runtime::block_on(async {
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/model", server.local_addr().unwrap());
            let files = [
                Asset {
                    name: "test.gz",
                    size: 2,
                    sha: "unused",
                    url: Box::leak(url.into_boxed_str()),
                },
                VAD,
            ];
            let progress = || Channel::new(|_| Ok(()));
            let cancel = async {
                let (mut socket, _) = server.accept().await.unwrap();
                socket
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nx")
                    .await
                    .unwrap();
                jobs.cancel("unrelated");
                assert!(jobs.0.lock().unwrap().is_some());
                jobs.cancel("old");
                let _ = socket.readable().await;
            };
            let run = jobs.run(dir.path(), "old".into(), &files, progress());
            let (result, _) =
                tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(run, cancel) })
                    .await
                    .unwrap();
            assert_eq!(result.unwrap_err(), "Download canceled.");
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
            jobs.run(dir.path(), "next".into(), &[], progress())
                .await
                .unwrap();
        });
    }

    #[test]
    fn download_only_selected_language_assets() {
        assert_eq!(Engine::Whisper.assets(Language::Auto).len(), 1);
        assert_eq!(Engine::Tiny.assets(Language::Auto).len(), 3);
        for lang in [Language::En, Language::Ru] {
            let assets = Engine::Tiny.assets(lang);
            assert_eq!(assets.len(), 2);
            assert!(!assets.iter().any(|a| a.name == LID.name));
        }
    }

    #[test]
    fn reject_same_length_corruption_before_decompression() {
        let dir = tempfile::tempdir().unwrap();
        let asset = Asset {
            name: "broken",
            size: 4,
            sha: "wrong",
            url: "",
        };
        std::fs::write(dir.path().join(asset.name), b"data").unwrap();
        assert!(
            asset
                .unpack(dir.path())
                .unwrap_err()
                .contains("verification")
        );
    }
}
