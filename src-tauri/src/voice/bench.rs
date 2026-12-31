use super::*;
use std::io::Write;

#[test]
#[ignore = "requires test/voice/corpus.py and downloaded models"]
fn paired_replay() {
    let dir = PathBuf::from(std::env::var_os("VOICE_DATA").unwrap());
    let data = dir.join("data");
    let rows: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(data.join("corpus.json")).unwrap()).unwrap();
    assert_eq!(rows.len(), 100);
    let name = std::env::var("VOICE_ENGINE").unwrap();
    let engine = match name.as_str() {
        "whisper" => Engine::Whisper,
        "tiny" => Engine::Tiny,
        _ => panic!("Unknown engine"),
    };
    let output_name = match std::env::var("VOICE_ARM").as_deref() {
        Ok(arm @ ("plain" | "project" | "control")) if name == "tiny" => arm.to_owned(),
        _ => name,
    };
    let mut output = std::fs::File::create(dir.join(format!("{output_name}.jsonl"))).unwrap();
    let control = AtomicU8::new(0);
    let cache = Cache::default();
    let labels = std::env::var_os("VOICE_CONTEXT")
        .map(|p| std::fs::read_to_string(p).unwrap())
        .unwrap_or_default();
    let digest_context = format!("{:x}", Sha256::digest(labels.as_bytes()));
    let names = labels.lines().map(str::to_owned).collect::<Vec<_>>();
    assert!(names.len() <= 5, "one project and up to four attachments");
    for row in rows {
        let id = row["id"].as_str().unwrap();
        let data = std::fs::read(data.join(format!("{id}.pcm"))).unwrap();
        let digest = format!("{:x}", Sha256::digest(&data));
        assert_eq!(row["sha256"], digest);
        let audio: Vec<_> = data
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let start = Instant::now();
        let pack = cache
            .acquire(&dir, Path::new(VAD_RESOURCE), engine, Language::Auto)
            .unwrap();
        let mut decoder = pack.start(SAMPLE_RATE, Language::Auto, &names).unwrap();
        let init = start.elapsed().as_secs_f64();
        let decode = Instant::now();
        let recording = Mutex::new(Recording::default());
        let mut first = None;
        let mut updates = 0;
        let mut first_compute = None;
        for (i, frame) in audio.chunks(SAMPLE_RATE / 10).enumerate() {
            recording.lock().unwrap().append(frame, 1, SAMPLE_RATE);
            if let Some(text) = decoder.update(&recording, false, &control).unwrap() {
                updates += 1;
                if !text.is_empty() {
                    first_compute.get_or_insert(decode.elapsed().as_secs_f64());
                    first.get_or_insert(((i + 1) * 1600).min(audio.len()) as f64 / 16000.);
                }
            }
        }
        let finish = Instant::now();
        decoder.update(&recording, true, &control).unwrap();
        let final_s = finish.elapsed().as_secs_f64();
        let elapsed = decode.elapsed().as_secs_f64();
        let result = serde_json::json!({
            "context_sha256": digest_context, "id": id, "sha256": digest,
            "text": decoder.final_text(), "first": first, "first_compute": first_compute,
            "init": init, "finish": final_s, "elapsed": elapsed, "updates": updates,
            "duration": audio.len() as f64 / SAMPLE_RATE as f64,
        });
        writeln!(output, "{result}").unwrap();
        drop(decoder);
        cache.put(pack);
    }
}

#[test]
#[ignore = "uses the pinned language pack and test/voice recordings"]
fn offline_languages_noise_context_and_cancel() {
    let dir = PathBuf::from(std::env::var_os("VOICE_DATA").unwrap());
    for (lang, id, script) in [
        (Language::Ru, "ru-000", 'а'..='я'),
        (Language::En, "en-020", 'a'..='z'),
    ] {
        let data = std::fs::read(dir.join(format!("data/{id}.pcm"))).unwrap();
        let samples: Vec<_> = data
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        let pack = Pack::load(&dir, Path::new(VAD_RESOURCE), Engine::Tiny, lang).unwrap();
        let control = AtomicU8::new(0);
        let mut decoder = pack
            .start(
                SAMPLE_RATE,
                lang,
                &["OrchardClient".into(), "ExampleWriter.rs".into()],
            )
            .unwrap();
        let recording = Mutex::new(Recording::default());
        for frame in samples.chunks(1024) {
            recording.lock().unwrap().append(frame, 1, SAMPLE_RATE);
            decoder.update(&recording, false, &control).unwrap();
        }
        decoder.update(&recording, true, &control).unwrap();
        let text = decoder.final_text().to_lowercase();
        assert!(text.chars().filter(|c| script.contains(c)).count() > 10);
        assert!(!text.contains("orchardclient"));
        let mut canceled = pack.start(SAMPLE_RATE, lang, &[]).unwrap();
        assert_eq!(
            canceled
                .update(&recording, true, &AtomicU8::new(DISCARD))
                .unwrap(),
            None
        );
        assert!(canceled.final_text().is_empty());
    }
    let pack = Pack::load(&dir, Path::new(VAD_RESOURCE), Engine::Tiny, Language::Auto).unwrap();
    for lang in [Language::Ru, Language::En, Language::Auto] {
        let mut decoder = pack.start(48000, lang, &[]).unwrap();
        let control = AtomicU8::new(0);
        let recording = Mutex::new(Recording::default());
        for i in 0..50 {
            let frame: Vec<_> = (0..4800)
                .map(|s| {
                    if i < 25 {
                        0.
                    } else {
                        (s as f32 * 0.026).sin() * 0.018
                    }
                })
                .collect();
            recording.lock().unwrap().append(&frame, 1, 48000);
            decoder.update(&recording, false, &control).unwrap();
        }
        decoder.update(&recording, true, &control).unwrap();
        assert!(decoder.final_text().is_empty());
    }
}

#[test]
#[ignore = "downloads the three pinned public files into a temporary directory"]
fn install_and_reuse_pack() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::Tiny;
    let downloads = assets::Downloads::default();
    tauri::async_runtime::block_on(async {
        assert!(!assets::ready(dir.path(), engine, Language::Auto).await);
        downloads
            .run(
                dir.path(),
                "job".into(),
                engine.assets(Language::Ru),
                Channel::new(|_| Ok(())),
            )
            .await
            .unwrap();
        assert!(assets::ready(dir.path(), engine, Language::Ru).await);
        assert!(!assets::ready(dir.path(), engine, Language::Auto).await);
        downloads
            .run(
                dir.path(),
                "job".into(),
                engine.assets(Language::Auto),
                Channel::new(|_| Ok(())),
            )
            .await
            .unwrap();
        assert!(assets::ready(dir.path(), engine, Language::Auto).await);
    });
    let cache = Cache::default();
    let vad = Path::new(VAD_RESOURCE);
    let pack = cache
        .acquire(dir.path(), vad, engine, Language::Auto)
        .unwrap();
    cache.put(pack);
    assert!(cache.ready(Language::Ru));
    let pack = cache
        .acquire(Path::new("not-on-disk"), vad, engine, Language::En)
        .unwrap();
    assert!(!cache.ready(Language::Ru));
    cache.put(pack);
    cache.expire(Duration::from_secs(60));
    assert!(cache.ready(Language::Auto));
    cache.expire(Duration::ZERO);
    assert!(!cache.ready(Language::Auto));
}
