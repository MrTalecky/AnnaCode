use super::*;
use tinyasr::{Event, Models, Session, Word, lid};

pub(super) struct Pack {
    models: Models,
    detector: Option<lid::Model>,
}

impl Pack {
    pub(super) fn load(directory: &Path, language: Language) -> Result<Self, String> {
        let vad = assets::VAD.unpack(directory)?;
        let mut models = Models::load(tinyasr::Files {
            asr: &assets::ASR.unpack(directory)?,
            vad: &vad,
        })?;
        let threads = thread::available_parallelism().map_or(1, |n| n.get().min(4));
        models.set_threads(threads);
        let detector = if matches!(language, Language::Auto) {
            let mut model = lid::Model::from_bytes(&assets::LID.unpack(directory)?)?;
            model.set_vad(&vad)?;
            model.set_threads(threads);
            Some(model)
        } else {
            None
        };
        Ok(Self { models, detector })
    }
    pub(super) fn supports(&self, language: Language) -> bool {
        !matches!(language, Language::Auto) || self.detector.is_some()
    }

    pub(super) fn start(&self, rate: usize, language: Language, context: &[String]) -> Live<'_> {
        Live {
            pack: self,
            rate,
            language,
            cursor: 0,
            pending: Vec::new(),
            session: None,
            words: Default::default(),
            emitted: String::new(),
            context: terms(context),
            rechecked: false,
            speech_start: 0,
            next_probe: SAMPLE_RATE * 3 / 2,
        }
    }
}

// Context is scoped to this recording. Only bias decoding, never rewrite the transcript.
fn terms(names: &[String]) -> Vec<String> {
    let mut hints = Vec::new();
    for (index, name) in names.iter().take(32).enumerate() {
        if name.len() > 1024 || name.contains(['/', '\\']) {
            continue;
        }
        // The first label is the project, whose dotted suffix is part of its name.
        let stem = name
            .rsplit_once('.')
            .filter(|(s, ext)| index != 0 && !s.is_empty() && ext.len() <= 5)
            .map_or(name.as_str(), |(stem, _)| stem);
        let parts: Vec<_> = stem
            .split(|c: char| !c.is_alphabetic())
            .filter(|s| !s.is_empty())
            .collect();
        let phrase = parts.join(" ");
        for token in std::iter::once(phrase.as_str()).chain(parts) {
            if (3..=32).contains(&token.chars().count())
                && !hints.iter().any(|t: &String| t.eq_ignore_ascii_case(token))
            {
                hints.push(token.to_owned());
                if hints.len() == 64 {
                    return hints;
                }
            }
        }
    }
    hints
}

pub(super) struct Live<'a> {
    pack: &'a Pack,
    rate: usize,
    language: Language,
    cursor: usize,
    pending: Vec<f32>,
    session: Option<Session<'a>>,
    words: Words,
    emitted: String,
    context: Vec<String>,
    rechecked: bool,
    next_probe: usize,
    speech_start: usize,
}

#[derive(Default)]
struct Words {
    stable: String,
    partial: String,
}

fn append(text: &mut String, words: Vec<Word>) {
    for w in words {
        if !text.is_empty() && !w.join {
            text.push(' ');
        }
        text.push_str(&w.text)
    }
}
impl Words {
    fn apply(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Commit(words) => {
                    append(&mut self.stable, words);
                    self.partial.clear()
                }
                Event::Replace(words) => {
                    self.stable.clear();
                    append(&mut self.stable, words);
                    self.partial.clear()
                }
                Event::Partial { open, tail } => {
                    self.partial.clear();
                    append(&mut self.partial, open);
                    append(&mut self.partial, tail)
                }
                Event::Eou { .. } => {}
            }
        }
    }
}

// Apply the existing phrase weight only to alphabetic Latin pieces. Exclude
// isolated capitals to avoid spelling out Russian acronyms in English.
// Only the full-context beam is affected. No text is substituted after decoding.
fn latin_bonus(piece: &str) -> f32 {
    let word = piece.strip_prefix('▁').unwrap_or(piece);
    if word.is_empty()
        || (word.len() == 1 && word.as_bytes()[0].is_ascii_uppercase())
        || !word.bytes().all(|c| c.is_ascii_alphabetic())
    {
        return 0.;
    }
    tinyasr::DEFAULT_CONTEXT_SCORE
}

// A recording can begin inside speech. Supply the onset detector with a quiet
// lead-in, without changing capture time, resampling, or subsequent chunks.
fn starts_in_speech(samples: &[f32]) -> bool {
    let head = &samples[..samples.len().min(SAMPLE_RATE / 10)];
    head.iter().map(|x| x * x).sum::<f32>() > SPEECH_RMS.powi(2) * head.len() as f32
}

fn with_onset(mut samples: Vec<f32>) -> Vec<f32> {
    if starts_in_speech(&samples) {
        let silence = SAMPLE_RATE / 5;
        samples.resize(samples.len() + silence, 0.);
        samples.rotate_right(silence);
    }
    samples
}

impl Live<'_> {
    fn begin(&mut self, lang: &str) -> Result<(), String> {
        let mut session = Session::new(
            &self.pack.models,
            lang,
            tinyasr::Options {
                low_cpu: true,
                ..Default::default()
            },
        )?;
        let hints: Vec<_> = self.context.iter().map(String::as_str).collect();
        session.set_context_phrases(&hints, tinyasr::DEFAULT_CONTEXT_SCORE);
        if lang == "ru" && matches!(self.language, Language::Auto) {
            session.set_token_bonus(latin_bonus);
        }
        self.session = Some(session);
        Ok(())
    }
}

impl Decoder for Live<'_> {
    fn update(
        &mut self,
        recording: &Mutex<Recording>,
        finish: bool,
        control: &AtomicU8,
    ) -> Result<Option<String>, String> {
        if control.load(Ordering::Relaxed) == DISCARD {
            return Ok(None);
        }
        // Process complete 10 ms blocks for common capture rates, keeping the tail until Stop.
        let samples = {
            let recording = recording.lock().expect("audio buffer");
            let n = recording.samples.len();
            let block = (self.rate / 100).max(1);
            let end = if finish { n } else { n - n % block };
            let data = recording.samples[self.cursor..end].to_vec();
            self.cursor = end;
            data
        };
        if samples.is_empty() && !finish {
            return Ok(None);
        }
        let samples = resample(samples, self.rate);
        let mut input = if self.session.is_none() {
            self.pending.extend(samples);
            let capture_len = self.pending.len();
            let lang = match self.language {
                Language::En => "en".into(),
                Language::Ru => "ru".into(),
                Language::Auto => {
                    if !finish && self.pending.len() < self.next_probe {
                        return Ok(None);
                    }
                    let detector = self
                        .pack
                        .detector
                        .as_ref()
                        .ok_or("Language detector unavailable")?;
                    self.pending = with_onset(std::mem::take(&mut self.pending));
                    let Some((lang, _)) = detector.detect(&self.pending, &["en", "ru"]) else {
                        // Bound the lookback and cost during extended silence.
                        let keep = capture_len.min(SAMPLE_RATE);
                        self.pending.drain(..self.pending.len() - keep);
                        self.next_probe = keep + SAMPLE_RATE;
                        return Ok(None);
                    };
                    lang
                }
            };
            // Do not replay all preceding silence when the user speaks late.
            self.speech_start = self
                .cursor
                .saturating_sub(capture_len * self.rate / SAMPLE_RATE);
            self.rechecked = finish || capture_len >= SAMPLE_RATE * 5;
            self.begin(&lang)?;
            std::mem::take(&mut self.pending)
        } else {
            samples
        };
        // A short opening (an acronym, for example) may predict the wrong language.
        // Confirm once with a wider window and replace the preview only if the language changed.
        if !self.rechecked
            && matches!(self.language, Language::Auto)
            && (finish || self.cursor - self.speech_start >= self.rate * 5)
        {
            self.rechecked = true;
            let prefix = recording.lock().expect("audio buffer").samples
                [self.speech_start..self.cursor]
                .to_vec();
            let audio = with_onset(resample(prefix, self.rate));
            if let Some((lang, _)) = self
                .pack
                .detector
                .as_ref()
                .and_then(|lid| lid.detect(&audio, &["en", "ru"]))
                && self.session.as_ref().is_some_and(|s| s.lang() != lang)
            {
                self.begin(&lang)?;
                self.words = Words::default();
                input = audio;
            }
        }
        let session = self.session.as_mut().expect("initialized above");
        for chunk in input.chunks(SAMPLE_RATE / 4) {
            if control.load(Ordering::Relaxed) == DISCARD {
                return Ok(None);
            }
            self.words.apply(session.push(chunk));
        }
        // finish re-decodes the open sentence with full context, including the final partial frame.
        if finish {
            self.words.apply(session.finish());
            self.words.partial.clear();
        }
        let text = format!("{} {}", self.words.stable, self.words.partial)
            .trim()
            .to_owned();
        if self.emitted == text {
            return Ok(None);
        }
        self.emitted.clone_from(&text);
        Ok(Some(text))
    }
    fn final_text(&self) -> String {
        self.words.stable.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn word(text: &str) -> Word {
        Word {
            text: text.into(),
            start: 0.,
            end: 1.,
            join: false,
        }
    }
    #[test]
    fn revisions_replace_only_the_open_sentence() {
        let mut w = Words::default();
        w.apply(vec![
            Event::Commit(vec![word("Первый.")]),
            Event::Partial {
                open: vec![word("Второй")],
                tail: vec![word("слог")],
            },
        ]);
        assert_eq!(w.partial, "Второй слог");
        w.apply(vec![Event::Commit(vec![word("Второй.")])]);
        assert_eq!(w.stable, "Первый. Второй.");
        assert!(w.partial.is_empty());
    }
    #[test]
    fn rapid_onset_does_not_depend_on_the_rest_of_the_recording() {
        assert!(!starts_in_speech(&[]));
        let mut audio = vec![0.; SAMPLE_RATE / 10];
        audio.extend([0.1; SAMPLE_RATE / 10]);
        assert!(!starts_in_speech(&audio));
        assert_eq!(with_onset(audio.clone()), audio);
        let short = audio.split_off(SAMPLE_RATE / 10);
        let padded = with_onset(short.clone());
        assert_eq!(&padded[SAMPLE_RATE / 5..], &short);
        assert!(padded[..SAMPLE_RATE / 5].iter().all(|&x| x == 0.));
    }

    #[test]
    fn script_bonus_skips_special_tokens_numbers_and_cyrillic() {
        for piece in ["", "▁", "▁Щ", "<unk>", "42", "▁X12", "▁U", "▁.", "▁Яa"] {
            assert_eq!(latin_bonus(piece), 0.);
        }
        assert!(latin_bonus("▁Gl") > 0.);
        assert!(latin_bonus("ow") > 0.);
    }

    #[test]
    fn vocabulary_is_bounded_and_scoped() {
        assert_eq!(
            terms(&["MyRepo-42".into(), "myrepo".into(), "a".repeat(90)]),
            ["MyRepo"]
        );
        assert_eq!(
            terms(&[
                "Acme.Cloud".into(),
                "winter-harvest.json".into(),
                "Winter_Harvest.md".into()
            ]),
            [
                "Acme Cloud",
                "Acme",
                "Cloud",
                "winter harvest",
                "winter",
                "harvest"
            ]
        );
        assert!(terms(&["folder/Secret.rs".into(), r"private\Draft.md".into()]).is_empty());
        assert!(terms(&[]).is_empty());
    }
}
