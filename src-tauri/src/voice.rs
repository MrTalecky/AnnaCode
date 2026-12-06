use std::{
    ffi::c_void,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{State, async_runtime::spawn_blocking, ipc::Channel};
use tokio::io::AsyncWriteExt;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    WhisperVadContext, WhisperVadContextParams, WhisperVadParams,
};

const MODEL_FILE: &str = "ggml-small-q5_1.bin";
const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin?download=true";
const MODEL_SHA256: &str = "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb";
const MODEL_SIZE: u64 = 190_085_487;
pub const VAD_RESOURCE: &str = "resources/voice/ggml-silero-v6.2.0.bin";
const SAMPLE_RATE: usize = 16_000;
const PHRASE_PAUSE_MS: usize = 700;
const RECORD_LIMIT: usize = 120;
const FINISH: u8 = 1;
const DISCARD: u8 = 2;

pub struct VoiceState {
    model: PathBuf,
    vad: PathBuf,
    download: tokio::sync::Mutex<()>,
    active: Mutex<Option<(String, Arc<AtomicU8>)>>,
}

impl VoiceState {
    pub fn new(app_data: &Path, vad: PathBuf) -> Self {
        Self {
            model: app_data.join("models").join(MODEL_FILE),
            vad,
            download: tokio::sync::Mutex::new(()),
            active: Mutex::new(None),
        }
    }

    fn ready(&self) -> bool {
        self.model
            .metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == MODEL_SIZE)
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Auto,
    En,
    Ru,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DictationEvent {
    Listening,
    Level { value: f32, seconds: u64 },
    Transcribing,
    Transcript { text: String },
}

#[tauri::command]
pub fn voice_model_ready(state: State<'_, VoiceState>) -> bool {
    state.ready()
}

#[tauri::command]
pub async fn download_voice_model(
    state: State<'_, VoiceState>,
    progress: Channel<f32>,
) -> Result<(), String> {
    let _job = state.download.lock().await;
    if state.ready() {
        return Ok(());
    }

    let directory = state
        .model
        .parent()
        .ok_or("Model directory is unavailable.")?;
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
        .get(MODEL_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| format!("Speech model download failed: {error}"))?;
    let mut sha = Sha256::new();
    let mut bytes = 0;
    let mut percentage = 0;
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        bytes += chunk.len() as u64;
        if bytes > MODEL_SIZE {
            return Err("The downloaded speech model has an unexpected size.".into());
        }
        sha.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| error.to_string())?;
        let next = bytes * 100 / MODEL_SIZE;
        if next > percentage {
            percentage = next;
            let _ = progress.send(bytes as f32 / MODEL_SIZE as f32);
        }
    }
    file.flush().await.map_err(|error| error.to_string())?;
    drop(file);
    if bytes != MODEL_SIZE || format!("{:x}", sha.finalize()) != MODEL_SHA256 {
        return Err(
            "The speech model failed its integrity check. Try downloading it again.".into(),
        );
    }
    temporary
        .persist(&state.model)
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn record_dictation(
    state: State<'_, VoiceState>,
    capture_id: String,
    language: Language,
    events: Channel<DictationEvent>,
) -> Result<Option<String>, String> {
    if !state.ready() {
        return Err("Download the speech model before recording.".into());
    }
    let control = Arc::new(AtomicU8::new(0));
    {
        let mut active = state.active.lock().expect("dictation state");
        if active.is_some() {
            return Err("Another dictation is already in progress.".into());
        }
        *active = Some((capture_id, control.clone()));
    }
    let model = state.model.clone();
    let vad = state.vad.clone();
    let result = spawn_blocking(move || capture(&model, &vad, language, &control, &events)).await;
    *state.active.lock().expect("dictation state") = None;
    result.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn stop_dictation(state: State<'_, VoiceState>, capture_id: String, discard: bool) {
    if let Some((id, signal)) = &*state.active.lock().expect("dictation state")
        && *id == capture_id
    {
        signal.fetch_max(if discard { DISCARD } else { FINISH }, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Recording {
    samples: Vec<f32>,
    energy: f32,
    speech: Vec<Range<usize>>,
    error: Option<String>,
}

fn input_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    recording: &Arc<Mutex<Recording>>,
) -> Result<Stream, cpal::BuildStreamError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let rate = config.sample_rate.0 as usize;
    let limit = rate * RECORD_LIMIT;
    let samples = recording.clone();
    let errors = recording.clone();
    device.build_input_stream(
        config,
        move |data: &[T], _| {
            let Ok(mut buffer) = samples.try_lock() else {
                return;
            };
            let start = buffer.samples.len();
            let available = limit.saturating_sub(start);
            let mut power = 0.0;
            let mut count = 0;
            for frame in data.chunks_exact(channels).take(available) {
                let mono = frame
                    .iter()
                    .map(|value| value.to_sample::<f32>())
                    .sum::<f32>()
                    / channels as f32;
                buffer.samples.push(mono);
                power += mono * mono;
                count += 1;
            }
            if count > 0 {
                buffer.energy = (power / count as f32).sqrt();
                if buffer.energy >= 0.002 {
                    let end = buffer.samples.len();
                    if let Some(phrase) = buffer.speech.last_mut()
                        && start - phrase.end < rate * PHRASE_PAUSE_MS / 1000
                    {
                        phrase.end = end;
                    } else {
                        buffer.speech.push(start..end);
                    }
                }
            }
        },
        move |error| {
            errors.lock().expect("audio buffer").error = Some(error.to_string());
        },
        None,
    )
}

#[cfg(target_os = "macos")]
fn microphone_allowed(control: &AtomicU8) -> Result<bool, String> {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    use std::sync::mpsc::{self, RecvTimeoutError};

    let denied = "Allow AnnieCode to use the microphone in System Settings → Privacy & Security → Microphone.";
    // The exported constant is AVFoundation's supported media type for audio.
    let media = unsafe { AVMediaTypeAudio }.ok_or("Microphone authorization is unavailable.")?;
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) } {
        AVAuthorizationStatus::Authorized => Ok(true),
        AVAuthorizationStatus::NotDetermined => {
            let (send, receive) = mpsc::channel();
            let callback = RcBlock::new(move |granted: Bool| {
                let _ = send.send(granted.as_bool());
            });
            // AVFoundation retains the block until the permission request completes.
            unsafe {
                AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &callback)
            };
            while control.load(Ordering::Relaxed) != DISCARD {
                match receive.recv_timeout(Duration::from_millis(100)) {
                    Ok(true) => return Ok(true),
                    Ok(false) => return Err(denied.into()),
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err("Microphone permission request was interrupted.".into());
                    }
                    Err(RecvTimeoutError::Timeout) => continue,
                }
            }
            Ok(false)
        }
        _ => Err(denied.into()),
    }
}

fn capture(
    model: &Path,
    vad_model: &Path,
    language: Language,
    control: &AtomicU8,
    events: &Channel<DictationEvent>,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    if !microphone_allowed(control)? {
        return Ok(None);
    }
    if control.load(Ordering::Relaxed) == DISCARD {
        return Ok(None);
    }
    let mut decoder = create_decoder(model)?;
    let mut vad = create_voice_detector(vad_model)?;
    if control.load(Ordering::Relaxed) == DISCARD {
        return Ok(None);
    }
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("No default microphone is available.")?;
    let format = device
        .default_input_config()
        .map_err(|error| format!("Microphone unavailable: {error}"))?;
    let config = format.config();
    let rate = config.sample_rate.0 as usize;
    if rate == 0 || config.channels == 0 {
        return Err("The microphone returned an invalid format.".into());
    }
    let recording = Arc::new(Mutex::new(Recording {
        samples: Vec::with_capacity(rate * RECORD_LIMIT),
        speech: Vec::with_capacity(RECORD_LIMIT * 2),
        ..Recording::default()
    }));
    let stream = match format.sample_format() {
        SampleFormat::F32 => input_stream::<f32>(&device, &config, &recording),
        SampleFormat::I16 => input_stream::<i16>(&device, &config, &recording),
        SampleFormat::U16 => input_stream::<u16>(&device, &config, &recording),
        _ => return Err("This microphone’s sample format is unsupported.".into()),
    }
    .map_err(|error| format!("Could not open the microphone: {error}"))?;
    stream
        .play()
        .map_err(|error| format!("Could not start the microphone: {error}"))?;
    if events.send(DictationEvent::Listening).is_err() {
        return Ok(None);
    }
    let start = Instant::now();
    let mut transcript = StreamingTranscript::new(rate);
    while control.load(Ordering::Relaxed) == 0
        && start.elapsed() < Duration::from_secs(RECORD_LIMIT as u64)
    {
        let level = {
            let buffer = recording.lock().expect("audio buffer");
            if let Some(error) = &buffer.error {
                return Err(format!("Microphone interrupted: {error}"));
            }
            (buffer.energy * 6.0).clamp(0.0, 1.0)
        };
        if events
            .send(DictationEvent::Level {
                value: level,
                seconds: start.elapsed().as_secs(),
            })
            .is_err()
        {
            return Ok(None);
        }
        let latest = transcript.update(&recording, false, |samples, committed| {
            transcribe_voice(
                &mut vad,
                &mut decoder,
                samples,
                language,
                control,
                committed,
            )
        });
        if control.load(Ordering::Relaxed) == DISCARD {
            return Ok(None);
        }
        if let Some(text) = latest?
            && events.send(DictationEvent::Transcript { text }).is_err()
        {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(55));
    }
    drop(stream);
    if control.load(Ordering::Relaxed) == DISCARD {
        return Ok(None);
    }
    {
        let buffer = recording.lock().expect("audio buffer");
        if let Some(error) = &buffer.error {
            return Err(format!("Microphone interrupted: {error}"));
        }
        if buffer.samples.is_empty() {
            return Err(
                "No microphone input. Check the app’s access in your system privacy settings."
                    .into(),
            );
        }
    }
    if events.send(DictationEvent::Transcribing).is_err() {
        return Ok(None);
    }
    let result = transcript.update(&recording, true, |samples, committed| {
        transcribe_voice(
            &mut vad,
            &mut decoder,
            samples,
            language,
            control,
            committed,
        )
    });
    if control.load(Ordering::Relaxed) == DISCARD {
        return Ok(None);
    }
    result?;
    Ok(Some(transcript.stable))
}

struct StreamingTranscript {
    rate: usize,
    offset: usize,
    attempted: usize,
    candidate: String,
    shown_phrase: String,
    stable: String,
    emitted: String,
    overlapping: bool,
}

impl StreamingTranscript {
    fn new(rate: usize) -> Self {
        Self {
            rate,
            offset: 0,
            attempted: 0,
            candidate: String::new(),
            shown_phrase: String::new(),
            stable: String::new(),
            emitted: String::new(),
            overlapping: false,
        }
    }

    fn update(
        &mut self,
        recording: &Mutex<Recording>,
        finishing: bool,
        mut decode: impl FnMut(&[f32], bool) -> Result<String, String>,
    ) -> Result<Option<String>, String> {
        loop {
            let buffer = recording.lock().expect("audio buffer");
            let rate = self.rate;
            let Some(utterance) = buffer
                .speech
                .iter()
                .find(|utterance| utterance.end > self.offset)
            else {
                return Ok(None);
            };
            let size = buffer.samples.len();
            let start = self.offset.max(utterance.start.saturating_sub(rate / 8));
            let voiced = utterance.end - start;
            let paused = size - utterance.end >= rate * PHRASE_PAUSE_MS / 1000;
            let limit = start + rate * 9;
            let forced = utterance.end > limit;
            let end = size.min(utterance.end + rate / 4).min(limit);
            let commit = finishing || paused || forced;
            let minimum = if commit { rate / 4 } else { rate * 9 / 10 };
            let new_audio = end.saturating_sub(self.attempted);
            if voiced < minimum && commit {
                self.offset = end;
                self.attempted = end;
                self.candidate.clear();
                self.shown_phrase.clear();
                self.overlapping = false;
                continue;
            }
            if voiced < minimum || (!commit && new_audio < rate * 6 / 10) {
                return Ok(None);
            }

            // Copy only the current phrase. The microphone continues filling the recording during decoding.
            let samples = buffer.samples[start..end].to_vec();
            drop(buffer);
            let decoded = decode(&resample(samples, rate), commit)?;
            let candidate = without_overlap(&self.stable, &decoded, self.overlapping);
            // Show words after two successive readings agree, or when the phrase
            // closes. Later passes can revise the unseen tail of the phrase.
            let confirmed = if commit {
                candidate.clone()
            } else {
                candidate
                    .split_whitespace()
                    .zip(self.candidate.split_whitespace())
                    .take_while(|(new, previous)| new == previous)
                    .map(|(word, _)| word)
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            extend_phrase(&mut self.shown_phrase, &confirmed);
            self.candidate = candidate;
            self.attempted = end;
            let mut text = self.stable.clone();
            append_words(&mut text, self.shown_phrase.split_whitespace());
            if commit {
                self.stable.clone_from(&text);
                self.offset = if forced { end - rate / 3 } else { end };
                self.overlapping = forced;
                self.candidate.clear();
                self.shown_phrase.clear();
                self.attempted = self.offset;
            }
            // Stopping may leave several windows buffered while the worker was decoding.
            if finishing {
                continue;
            }
            return Ok((text != self.emitted).then(|| {
                self.emitted.clone_from(&text);
                text
            }));
        }
    }
}

fn without_overlap(stable: &str, phrase: &str, overlapping: bool) -> String {
    if !overlapping || stable.is_empty() {
        return phrase.trim().to_owned();
    }
    let left: Vec<_> = stable.split_whitespace().map(normalize_word).collect();
    let words: Vec<_> = phrase.split_whitespace().collect();
    let right: Vec<_> = words.iter().map(|word| normalize_word(word)).collect();
    let overlap = (1..=left.len().min(right.len()).min(5))
        .rev()
        .find(|count| left[left.len() - *count..] == right[..*count])
        .unwrap_or(0);
    words[overlap..].join(" ")
}

fn extend_phrase(shown: &mut String, candidate: &str) {
    let count = shown.split_whitespace().count();
    let words: Vec<_> = candidate.split_whitespace().collect();
    if words.is_empty() {
        return;
    }
    // A re-decode can insert or drop a word earlier in the phrase. Align to
    // the most recent visible words near the old boundary before appending.
    let anchor: Vec<_> = shown
        .split_whitespace()
        .skip(count.saturating_sub(3))
        .map(normalize_word)
        .collect();
    let start = if anchor.is_empty() {
        0
    } else {
        let lower = count.saturating_sub(2).max(anchor.len());
        let upper = (count + 2).min(words.len());
        (lower..=upper)
            .filter_map(|end| {
                let matches = words[..end]
                    .iter()
                    .rev()
                    .map(|word| normalize_word(word))
                    .zip(anchor.iter().rev())
                    .take_while(|(word, visible)| word == *visible)
                    .count();
                (matches >= anchor.len().min(2)).then_some((end, matches))
            })
            .max_by_key(|(end, matches)| (*matches, std::cmp::Reverse(end.abs_diff(count))))
            .map_or(count.min(words.len()), |(end, _)| end)
    };
    append_words(shown, words[start..].iter().copied());
}

fn append_words<'a>(text: &mut String, words: impl Iterator<Item = &'a str>) {
    for word in words {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word);
    }
}

fn normalize_word(word: &str) -> String {
    word.trim_matches(|character: char| !character.is_alphanumeric())
        .to_lowercase()
}

fn resample(audio: Vec<f32>, rate: usize) -> Vec<f32> {
    if rate == SAMPLE_RATE || audio.is_empty() {
        return audio;
    }
    let step = rate as f64 / SAMPLE_RATE as f64;
    let length = audio.len() * SAMPLE_RATE / rate;
    (0..length)
        .map(|index| {
            let position = index as f64 * step;
            let start = position as usize;
            if step >= 2.0 {
                let end = (((index + 1) as f64 * step) as usize).min(audio.len());
                audio[start..end].iter().sum::<f32>() / (end - start) as f32
            } else {
                let fraction = position.fract() as f32;
                audio[start] * (1.0 - fraction) + audio[(start + 1).min(audio.len() - 1)] * fraction
            }
        })
        .collect()
}

fn create_decoder(model: &Path) -> Result<WhisperState, String> {
    whisper_rs::install_logging_hooks();
    let context = WhisperContext::new_with_params(model, WhisperContextParameters::default())
        .map_err(|error| format!("Could not load the speech model: {error}"))?;
    context.create_state().map_err(|error| error.to_string())
}

fn create_voice_detector(model: &Path) -> Result<WhisperVadContext, String> {
    let path = model.to_str().ok_or("Invalid speech detector path.")?;
    let mut params = WhisperVadContextParams::new();
    params.set_n_threads(1);
    params.set_use_gpu(false);
    WhisperVadContext::new(path, params)
        .map_err(|error| format!("Could not load the speech detector: {error}"))
}

fn transcribe_voice(
    vad: &mut WhisperVadContext,
    state: &mut WhisperState,
    samples: &[f32],
    language: Language,
    control: &AtomicU8,
    committed: bool,
) -> Result<String, String> {
    let mut params = WhisperVadParams::new();
    params.set_min_speech_duration(170);
    params.set_speech_pad(160);
    let regions = vad
        .segments_from_samples(params, samples)
        .map_err(|error| format!("Could not detect speech in the recording: {error}"))?;
    let Some(start) = regions.get_segment_start_timestamp(0) else {
        return Ok(String::new());
    };
    let end = regions
        .get_segment_end_timestamp(regions.num_segments() - 1)
        .unwrap_or(start);
    let to_sample = |centiseconds: f32| {
        ((centiseconds * (SAMPLE_RATE / 100) as f32) as usize).min(samples.len())
    };
    transcribe(
        state,
        &samples[to_sample(start)..to_sample(end).max(to_sample(start))],
        language,
        control,
        committed,
    )
}

fn transcribe(
    state: &mut WhisperState,
    samples: &[f32],
    language: Language,
    control: &AtomicU8,
    committed: bool,
) -> Result<String, String> {
    if samples.is_empty() {
        return Ok(String::new());
    }
    let strategy = if committed {
        SamplingStrategy::BeamSearch {
            beam_size: 4,
            patience: 1.0,
        }
    } else {
        SamplingStrategy::Greedy { best_of: 1 }
    };
    let mut parameters = FullParams::new(strategy);
    parameters.set_language(Some(match language {
        Language::Auto => "auto",
        Language::En => "en",
        Language::Ru => "ru",
    }));
    parameters.set_translate(false);
    parameters.set_no_context(true);
    parameters.set_no_timestamps(true);
    // One encoder position covers 20 ms. Give short, in-flight windows a little padding.
    let minimum_context = if committed { 375 } else { 225 };
    parameters.set_audio_ctx(
        (samples.len().div_ceil(SAMPLE_RATE / 50) + 60).clamp(minimum_context, 1500) as i32,
    );
    parameters.set_print_special(false);
    parameters.set_print_progress(false);
    parameters.set_print_realtime(false);
    parameters.set_print_timestamps(false);
    unsafe extern "C" fn canceled(data: *mut c_void) -> bool {
        // The pointer is supplied below and lives for the entire synchronous decode.
        unsafe { &*data.cast::<AtomicU8>() }.load(Ordering::Relaxed) == DISCARD
    }
    // Whisper calls this only while full() runs. The callback reads a shared atomic.
    unsafe {
        parameters.set_abort_callback(Some(canceled));
        parameters.set_abort_callback_user_data(std::ptr::from_ref(control).cast_mut().cast());
    }
    state
        .full(parameters, samples)
        .map_err(|error| format!("Could not transcribe the recording: {error}"))?;
    state
        .as_iter()
        .map(|segment| segment.to_str().map(str::to_owned))
        .collect::<Result<Vec<_>, _>>()
        .map(|segments| {
            segments
                .iter()
                .map(String::as_str)
                .filter(|text| !is_non_speech_annotation(text))
                .collect::<String>()
                .trim()
                .to_owned()
        })
        .map_err(|error| error.to_string())
}

fn is_non_speech_annotation(text: &str) -> bool {
    let text = text.trim();
    let Some(label) = text
        .strip_prefix('[')
        .and_then(|text| text.strip_suffix(']'))
        .or_else(|| {
            text.strip_prefix('(')
                .and_then(|text| text.strip_suffix(')'))
        })
    else {
        return false;
    };
    matches!(
        label.to_ascii_lowercase().as_str(),
        "blank_audio" | "music playing" | "music" | "indistinct" | "inaudible" | "silence"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_whisper_annotations_without_discarding_spoken_text() {
        assert!(is_non_speech_annotation(" [BLANK_AUDIO] "));
        assert!(is_non_speech_annotation("(indistinct)"));
        assert!(!is_non_speech_annotation("Play some music."));
        assert!(!is_non_speech_annotation("(See the document.)"));
    }

    #[test]
    fn converts_capture_rates_to_16_khz_and_handles_silence() {
        let downsampled = resample(vec![0.0, 0.3, 0.6, 0.3, 0.6, 0.9], 48_000);
        assert_eq!(downsampled.len(), 2);
        for (sample, expected) in downsampled.iter().zip([0.3, 0.6]) {
            assert!((sample - expected).abs() < 0.00001);
        }
        assert_eq!(resample(vec![0.0, 0.5], 8_000), vec![0.0, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn streams_a_preview_and_commits_buffered_phrases_once() {
        let rate = SAMPLE_RATE;
        let recording = Mutex::new(Recording {
            samples: vec![0.1; rate * 4],
            speech: Vec::from([rate * 3..rate * 4]),
            ..Recording::default()
        });
        let mut transcript = StreamingTranscript::new(rate);
        assert_eq!(
            transcript
                .update(&recording, false, |audio, committed| {
                    assert!(!committed);
                    assert_eq!(audio.len(), rate + rate / 8);
                    Ok("hello".into())
                })
                .unwrap()
                .as_deref(),
            None
        );

        {
            let mut buffer = recording.lock().unwrap();
            buffer.samples.resize(rate * 6, 0.1);
            buffer.speech.push(rate * 5..rate * 6);
        }
        let mut phrases = ["Hello.", "How are you?"].into_iter();
        transcript
            .update(&recording, true, |_, committed| {
                assert!(committed);
                Ok(phrases.next().unwrap().into())
            })
            .unwrap();
        assert_eq!(transcript.stable, "Hello. How are you?");
        assert!(phrases.next().is_none());
        assert_eq!(
            without_overlap("Open the folder.", "the folder and test", true),
            "and test"
        );
        assert_eq!(without_overlap("yes", "yes", false), "yes");
    }

    #[test]
    fn revised_hypotheses_only_append_to_visible_words() {
        let rate = SAMPLE_RATE;
        let recording = Mutex::new(Recording {
            samples: vec![0.1; rate],
            speech: Vec::from([0..rate]),
            ..Recording::default()
        });
        let mut transcript = StreamingTranscript::new(rate);
        let mut update = |size, hypothesis: &str| {
            let mut buffer = recording.lock().unwrap();
            buffer.samples.resize(size, 0.1);
            buffer.speech[0].end = size;
            drop(buffer);
            transcript
                .update(&recording, false, |_, _| Ok(hypothesis.into()))
                .unwrap()
        };
        assert_eq!(update(rate, "Открой проект и проверь"), None);
        assert_eq!(
            update(rate * 2, "Открой проект и посмотри").as_deref(),
            Some("Открой проект и")
        );
        assert_eq!(
            update(rate * 3, "Открой мой проект и посмотри документ"),
            None
        );
        transcript
            .update(&recording, true, |_, _| {
                Ok("Открой мой проект и посмотри документ.".into())
            })
            .unwrap();
        assert_eq!(transcript.stable, "Открой проект и посмотри документ.");
    }

    #[test]
    #[ignore = "requires a downloaded model and bilingual 16 kHz mono float PCM fixtures"]
    fn transcribes_english_and_russian_offline() {
        let fixtures = PathBuf::from(std::env::var_os("HARNESS_VOICE_FIXTURES").unwrap());
        for (locale, words, language) in [
            ("en", ["microphone", "project"], Language::En),
            ("ru", ["микрофон", "проект"], Language::Ru),
        ] {
            let pcm = std::fs::read(fixtures.join(format!("{locale}.f32le"))).unwrap();
            let samples: Vec<_> = pcm
                .chunks_exact(4)
                .map(|part| f32::from_le_bytes(part.try_into().unwrap()))
                .collect();
            for setting in [language, Language::Auto] {
                let mut decoder = create_decoder(&fixtures.join(MODEL_FILE)).unwrap();
                let control = AtomicU8::new(0);
                let mut vad = create_voice_detector(
                    &Path::new(env!("CARGO_MANIFEST_DIR")).join(VAD_RESOURCE),
                )
                .unwrap();
                let noise: Vec<_> = (0..SAMPLE_RATE * 2)
                    .map(|i| (i as f32 * 0.026).sin() * 0.018)
                    .collect();
                assert!(
                    transcribe_voice(&mut vad, &mut decoder, &noise, setting, &control, true)
                        .unwrap()
                        .is_empty()
                );
                let mut stream = StreamingTranscript::new(SAMPLE_RATE);
                let prefix = SAMPLE_RATE * 2;
                let recording = Mutex::new(Recording {
                    samples: samples[..prefix].to_vec(),
                    speech: Vec::from([0..prefix]),
                    ..Recording::default()
                });
                let partial = stream
                    .update(&recording, false, |audio, committed| {
                        transcribe_voice(
                            &mut vad,
                            &mut decoder,
                            audio,
                            setting,
                            &control,
                            committed,
                        )
                    })
                    .unwrap();
                assert!(partial.is_none());
                {
                    let mut buffer = recording.lock().unwrap();
                    buffer.samples.clone_from(&samples);
                    buffer.speech[0].end = samples.len();
                }
                stream
                    .update(&recording, true, |audio, committed| {
                        transcribe_voice(
                            &mut vad,
                            &mut decoder,
                            audio,
                            setting,
                            &control,
                            committed,
                        )
                    })
                    .unwrap();
                let text = stream.stable;
                println!("{locale}: {text}");
                assert!(
                    words.iter().all(|word| text.to_lowercase().contains(word)),
                    "{locale}: {text}"
                );
            }
        }
    }
}
