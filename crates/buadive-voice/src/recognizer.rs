//! The model lives on the voice worker. Each mic capture borrows it, and each
//! utterance gets a fresh streaming decoder, including after a manual mute.
use crate::ffi::TranscribeEngine;
use anyhow::{Context, Result, anyhow, ensure};
use buadive_core::{SpeechModel, VoiceConfig};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};
use tinyasr::{Event, Files, Models, Options, Session, Word};

type Pack = (&'static str, &'static str, u64, &'static str);
pub const BENGALI: Pack = (
    "bn.tzf.gz",
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/bn.tzf.gz",
    35_834_382,
    "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791",
);
pub const SILERO: Pack = (
    "silero_vad.onnx.gz",
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/silero_vad.onnx.gz",
    1_936_861,
    "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
);

// Verify the actual bytes we decode on every load, even after a cache hit.
fn unpack(path: &Path, pack: Pack, raw_len: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path).with_context(|| format!("Open {}", path.display()))?
        .take(pack.2 + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 == pack.2 && format!("{:x}", Sha256::digest(&data)) == pack.3,
        "{} is corrupt. Retry the download in Voice settings.", pack.0);
    let mut out = Vec::with_capacity(raw_len);
    GzDecoder::new(data.as_slice()).take(raw_len as u64 + 1).read_to_end(&mut out)?;
    ensure!(out.len() == raw_len, "Unexpected unpacked size for {}", pack.0);
    Ok(out)
}

pub enum Recognizer {
    Existing(Box<TranscribeEngine>),
    Bengali(Box<Models>),
}

impl Recognizer {
    pub fn load_for_voice(cfg: &VoiceConfig) -> Result<Self> {
        if SpeechModel::from_path(&cfg.stt_model_path) != SpeechModel::TinyAsrBengali {
            return Ok(Self::Existing(Box::new(TranscribeEngine::load_for_voice(cfg)?)));
        }
        let path = Path::new(&cfg.stt_model_path);
        let asr = unpack(path, BENGALI, 40_115_488)?;
        let vad = silero_bytes(path)?;
        let mut models = Models::load(Files { asr: &asr, vad: &vad }).map_err(|e| anyhow!(e))?;
        ensure!(models.langs().contains(&"bn"), "Bengali language missing in TinyASR pack");
        models.set_threads(cfg.n_threads.clamp(1, 8) as usize);
        Ok(Self::Bengali(Box::new(models)))
    }

    pub fn label(&self) -> String {
        match self {
            Self::Existing(e) => format!("{} (transcribe.cpp {})", e.model_label(), e.version()),
            Self::Bengali(_) => "TinyASR Bengali · CPU".into(),
        }
    }

    pub fn stream(&mut self) -> Stream<'_> {
        match self {
            Self::Existing(e) => Stream::Existing(e),
            Self::Bengali(m) => Stream::Bengali {
                models: m, session: None, words: Transcript::default(),
            },
        }
    }
}

pub(crate) fn silero_bytes(model: &Path) -> Result<Vec<u8>> {
    unpack(&model.with_file_name(SILERO.0), SILERO, 2_204_103)
}

pub enum Stream<'m> {
    Existing(&'m mut TranscribeEngine),
    Bengali {
        models: &'m Models,
        session: Option<Box<Session<'m>>>,
        words: Transcript,
    },
}

impl<'m> Stream<'m> {
    pub fn begin_stream(&mut self) -> Result<()> {
        match self {
            Self::Existing(e) => e.begin_stream(),
            Self::Bengali { models, session, words } => {
                *words = Transcript::default();
                let start = std::time::Instant::now();
                let options = Options {
                    low_cpu: true,
                    clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
                    ..Default::default()
                };
                *session = Some(Box::new(Session::new(*models, "bn", options).map_err(anyhow::Error::msg)?));
                Ok(())
            }
        }
    }

    pub fn feed_voiced(&mut self, frame: &[f32], voiced: bool) -> Result<String> {
        match self {
            Self::Existing(e) => e.feed_voiced(frame, voiced),
            Self::Bengali { session, words, .. } => {
                let events = session.as_mut().context("TinyASR stream not started")?.push(frame);
                Ok(words.apply(events))
            }
        }
    }

    pub fn finalize(&mut self) -> Result<String> {
        match self {
            Self::Existing(e) => e.finalize(),
            Self::Bengali { session, words, .. } => {
                let events = session.take().context("TinyASR stream not started")?.finish();
                Ok(words.apply(events))
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::Existing(e) => e.reset(),
            Self::Bengali { session, words, .. } => {
                *session = None;
                *words = Transcript::default();
            }
        }
    }

    pub fn allows_fuzzy_names(&self) -> bool {
        matches!(self, Self::Existing(e) if e.allows_fuzzy_names())
    }

    #[cfg(target_os = "linux")]
    pub fn decoded_through_pause(&self) -> bool {
        matches!(self, Self::Existing(e) if e.decoded_through_pause())
    }
}

#[derive(Default)]
pub struct Transcript {
    fixed: String,
    display: String,
}

fn append(text: &mut String, words: Vec<Word>) {
    for word in words {
        if !word.join && !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

impl Transcript {
    fn apply(&mut self, events: Vec<Event>) -> String {
        for event in events {
            match event {
                Event::Commit(words) => {
                    append(&mut self.fixed, words);
                    self.display.clone_from(&self.fixed);
                }
                Event::Replace(words) => {
                    self.fixed.clear();
                    append(&mut self.fixed, words);
                    self.display.clone_from(&self.fixed);
                }
                Event::Partial { open, tail } => {
                    self.display.clone_from(&self.fixed);
                    append(&mut self.display, open);
                    append(&mut self.display, tail);
                }
                Event::Eou { .. } => {}
            }
        }
        self.display.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revised_bengali_partials_never_duplicate_committed_words() {
        let w = |s: &str| Word { text: s.into(), start: 0., end: 0., join: s == "।" };
        let mut t = Transcript::default();
        assert_eq!(t.apply(vec![Event::Commit(vec![w("ফাইল")]),
            Event::Partial { open: vec![], tail: vec![w("খুল")] }]), "ফাইল খুল");
        assert_eq!(t.apply(vec![Event::Partial { open: vec![w("খোলো")], tail: vec![w("।")] }]), "ফাইল খোলো।");
        assert_eq!(t.apply(vec![Event::Commit(vec![w("খোলো"), w("।")])]), "ফাইল খোলো।");
        assert_eq!(t.apply(vec![Event::Replace(vec![w("শেষ")])]), "শেষ");
    }

    #[test]
    #[ignore = "Requires the pinned TinyASR files in BUADIVE_TINY_DIR"]
    fn load_real_bengali_pack() -> Result<()> {
        let dir = std::path::PathBuf::from(std::env::var_os("BUADIVE_TINY_DIR").context("model directory")?);
        let cfg = VoiceConfig {
            stt_model_path: dir.join(BENGALI.0).to_string_lossy().into_owned(),
            ..Default::default()
        };
        let mut model = Recognizer::load_for_voice(&cfg)?;
        let mut stream = model.stream();
        let mut vad = crate::VadEngine::for_voice(&cfg);
        assert_eq!(vad.label(), "Silero Neural VAD");
        stream.begin_stream()?;
        for _ in 0..20 {
            let samples = [0.; 512];
            let (voiced, _, _, _) = vad.process(&samples);
            assert!(!voiced);
            stream.feed_voiced(&samples, voiced)?;
        }
        stream.finalize()?;
        Ok(())
    }
}
