//! Desktop audio playback backend powered by `rodio` (`feature = "desktop"`).
//!
//! `RodioBackend` isolates `rodio::OutputStream` on a dedicated background worker
//! thread so the backend itself is `Send` and `#![forbid(unsafe_code)]` across
//! Windows, Linux, and macOS.

use std::io::Cursor;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use rodio::{Decoder, DeviceSinkBuilder, Player, Source};

use crate::backend::AudioBackend;
use crate::types::{clamp_volume, AudioChannel, AudioError};

/// Resolves logical track identifiers into raw encoded audio bytes (OGG/WAV/MP3/FLAC).
pub trait AudioAssetLoader: Send + 'static {
    /// Loads the raw encoded bytes for `track`.
    fn load_bytes(&self, track: &str) -> Result<Vec<u8>, AudioError>;
}

/// Simple filesystem-backed [`AudioAssetLoader`] resolving track keys relative to a root directory.
#[derive(Debug, Clone)]
pub struct FileAssetLoader {
    root: PathBuf,
}

impl FileAssetLoader {
    /// Creates a new [`FileAssetLoader`] rooted at `root`.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

fn validate_contained_audio_path(root: &Path, track: &str) -> Result<PathBuf, AudioError> {
    if track.is_empty() || track.contains('\0') {
        return Err(AudioError::Backend {
            message: format!("invalid audio asset path '{track}'"),
        });
    }
    let rel = Path::new(track);
    if rel.is_absolute() {
        return Err(AudioError::Backend {
            message: format!("audio asset path must be relative: '{track}'"),
        });
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AudioError::Backend {
                    message: format!("audio asset path escapes root directory: '{track}'"),
                });
            }
        }
    }
    // Also reject leading slashes/backslashes, NUL bytes, drive prefixes, and backslash traversal.
    if track.starts_with('/')
        || track.starts_with('\\')
        || track.contains('\0')
        || track.split(['/', '\\']).any(|seg| seg == "..")
        || (track.len() >= 2
            && track.as_bytes()[0].is_ascii_alphabetic()
            && track.as_bytes()[1] == b':')
    {
        return Err(AudioError::Backend {
            message: format!("audio asset path escapes root directory: '{track}'"),
        });
    }

    let joined = root.join(rel);
    if let (Ok(canon_root), Ok(canon_target)) = (root.canonicalize(), joined.canonicalize()) {
        if !canon_target.starts_with(&canon_root) {
            return Err(AudioError::Backend {
                message: format!("resolved audio asset path escapes root directory: '{track}'"),
            });
        }
        return Ok(canon_target);
    }
    Ok(joined)
}

impl AudioAssetLoader for FileAssetLoader {
    fn load_bytes(&self, track: &str) -> Result<Vec<u8>, AudioError> {
        let path = validate_contained_audio_path(&self.root, track)?;
        std::fs::read(&path).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                AudioError::AssetNotFound {
                    track: track.to_string(),
                }
            } else {
                AudioError::Backend {
                    message: format!("failed to read '{}': {err}", path.display()),
                }
            }
        })
    }
}

impl<F> AudioAssetLoader for F
where
    F: Fn(&str) -> Result<Vec<u8>, AudioError> + Send + 'static,
{
    fn load_bytes(&self, track: &str) -> Result<Vec<u8>, AudioError> {
        (self)(track)
    }
}

enum WorkerMsg {
    Play {
        channel: AudioChannel,
        track: String,
        looping: bool,
        gain: f32,
        reply: Sender<Result<(), AudioError>>,
    },
    Stop {
        channel: AudioChannel,
        reply: Sender<Result<(), AudioError>>,
    },
    SetGain {
        channel: AudioChannel,
        gain: f32,
        reply: Sender<Result<(), AudioError>>,
    },
    Pause {
        channel: AudioChannel,
        reply: Sender<Result<(), AudioError>>,
    },
    Resume {
        channel: AudioChannel,
        reply: Sender<Result<(), AudioError>>,
    },
    IsFinished {
        channel: AudioChannel,
        reply: Sender<bool>,
    },
    Shutdown,
}

/// Desktop [`AudioBackend`] powered by `rodio`.
pub struct RodioBackend {
    tx: Sender<WorkerMsg>,
    worker: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for RodioBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RodioBackend")
            .field("active", &self.worker.is_some())
            .finish()
    }
}

impl RodioBackend {
    /// Initializes the default desktop audio output device on a dedicated audio worker thread.
    ///
    /// Returns [`AudioError::Backend`] if no audio output device is available (e.g. headless CI).
    pub fn try_new<L: AudioAssetLoader>(loader: L) -> Result<Self, AudioError> {
        let (init_tx, init_rx) = mpsc::channel::<Result<(), AudioError>>();
        let (tx, rx) = mpsc::channel::<WorkerMsg>();

        let worker = thread::Builder::new()
            .name("vn-audio-rodio".to_string())
            .spawn(move || {
                let sink_handle = match DeviceSinkBuilder::open_default_sink() {
                    Ok(handle) => handle,
                    Err(err) => {
                        let _ = init_tx.send(Err(AudioError::Backend {
                            message: format!("failed to open default audio output: {err}"),
                        }));
                        return;
                    }
                };

                let mut sinks: [Option<Player>; 4] = [None, None, None, None];
                for slot in &mut sinks {
                    *slot = Some(Player::connect_new(sink_handle.mixer()));
                }

                if init_tx.send(Ok(())).is_err() {
                    return;
                }

                while let Ok(msg) = rx.recv() {
                    match msg {
                        WorkerMsg::Play {
                            channel,
                            track,
                            looping,
                            gain,
                            reply,
                        } => {
                            let res = (|| -> Result<(), AudioError> {
                                let bytes = loader.load_bytes(&track)?;
                                let decoder = Decoder::new(Cursor::new(bytes)).map_err(|err| {
                                    AudioError::DecodeFailed {
                                        track: track.clone(),
                                        reason: err.to_string(),
                                    }
                                })?;
                                let new_sink = Player::connect_new(sink_handle.mixer());
                                new_sink.set_volume(clamp_volume(gain));
                                if looping {
                                    new_sink.append(decoder.repeat_infinite());
                                } else {
                                    new_sink.append(decoder);
                                }
                                new_sink.play();
                                if let Some(old) = sinks[channel.index()].replace(new_sink) {
                                    old.stop();
                                }
                                Ok(())
                            })();
                            let _ = reply.send(res);
                        }
                        WorkerMsg::Stop { channel, reply } => {
                            if let Some(sink) = &sinks[channel.index()] {
                                sink.stop();
                            }
                            let _ = reply.send(Ok(()));
                        }
                        WorkerMsg::SetGain {
                            channel,
                            gain,
                            reply,
                        } => {
                            if let Some(sink) = &sinks[channel.index()] {
                                sink.set_volume(clamp_volume(gain));
                            }
                            let _ = reply.send(Ok(()));
                        }
                        WorkerMsg::Pause { channel, reply } => {
                            if let Some(sink) = &sinks[channel.index()] {
                                sink.pause();
                            }
                            let _ = reply.send(Ok(()));
                        }
                        WorkerMsg::Resume { channel, reply } => {
                            if let Some(sink) = &sinks[channel.index()] {
                                sink.play();
                            }
                            let _ = reply.send(Ok(()));
                        }
                        WorkerMsg::IsFinished { channel, reply } => {
                            let finished =
                                sinks[channel.index()].as_ref().is_none_or(Player::empty);
                            let _ = reply.send(finished);
                        }
                        WorkerMsg::Shutdown => {
                            for sink in sinks.into_iter().flatten() {
                                sink.stop();
                            }
                            break;
                        }
                    }
                }
            })
            .map_err(|err| AudioError::Backend {
                message: format!("failed to spawn audio worker thread: {err}"),
            })?;

        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                tx,
                worker: Some(worker),
            }),
            Ok(Err(err)) => {
                let _ = worker.join();
                Err(err)
            }
            Err(_) => {
                let _ = worker.join();
                Err(AudioError::Backend {
                    message: "audio worker exited during initialization".to_string(),
                })
            }
        }
    }

    fn send_and_wait<F>(&self, build: F) -> Result<(), AudioError>
    where
        F: FnOnce(Sender<Result<(), AudioError>>) -> WorkerMsg,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(build(reply_tx))
            .map_err(|_| AudioError::Backend {
                message: "audio worker channel disconnected".to_string(),
            })?;
        reply_rx.recv().map_err(|_| AudioError::Backend {
            message: "audio worker dropped reply".to_string(),
        })?
    }
}

impl Drop for RodioBackend {
    fn drop(&mut self) {
        let _ = self.tx.send(WorkerMsg::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl AudioBackend for RodioBackend {
    fn play(
        &mut self,
        channel: AudioChannel,
        track: &str,
        looping: bool,
        gain: f32,
    ) -> Result<(), AudioError> {
        let track = track.to_string();
        self.send_and_wait(|reply| WorkerMsg::Play {
            channel,
            track,
            looping,
            gain: clamp_volume(gain),
            reply,
        })
    }

    fn stop(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.send_and_wait(|reply| WorkerMsg::Stop { channel, reply })
    }

    fn set_gain(&mut self, channel: AudioChannel, gain: f32) -> Result<(), AudioError> {
        self.send_and_wait(|reply| WorkerMsg::SetGain {
            channel,
            gain: clamp_volume(gain),
            reply,
        })
    }

    fn pause(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.send_and_wait(|reply| WorkerMsg::Pause { channel, reply })
    }

    fn resume(&mut self, channel: AudioChannel) -> Result<(), AudioError> {
        self.send_and_wait(|reply| WorkerMsg::Resume { channel, reply })
    }

    fn is_finished(&self, channel: AudioChannel) -> bool {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(WorkerMsg::IsFinished {
                channel,
                reply: reply_tx,
            })
            .is_err()
        {
            return false;
        }
        reply_rx.recv().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_asset_loader_rejects_traversal_and_absolute_paths() {
        let root = std::env::temp_dir().join("vn_audio_traversal_test");
        let _ = std::fs::create_dir_all(&root);
        let loader = FileAssetLoader::new(&root);

        for bad in [
            "",
            "../secret.ogg",
            "..\\secret.ogg",
            "sub/../../secret.ogg",
            "/etc/passwd",
            "C:\\Windows\\System32\\cmd.exe",
            "a\0b.ogg",
        ] {
            let err = loader
                .load_bytes(bad)
                .expect_err("traversal path must be rejected");
            assert!(
                matches!(err, AudioError::Backend { .. }),
                "expected Backend error for {bad:?}, got {err:?}"
            );
        }

        let valid = loader.load_bytes("missing.ogg");
        assert!(matches!(valid, Err(AudioError::AssetNotFound { .. })));
    }
}
