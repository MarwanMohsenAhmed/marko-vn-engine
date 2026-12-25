//! Audio cue data: channels/actions/cues are descriptive outputs
//! of a simulation step (not an event bus). Shells own playback;
//! this crate only carries and encodes the command.

/// Audio channels. `Background`/`Weather`/`Sound2` mirror the extra
/// Ren'Py channels the source game registers, so e.g. storm
/// (background) and rain (weather) layer instead of replacing each
/// other, and `sound2` one-shots never loop. `Ambient` is the
/// generic fallback for unknown channel names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AudioChannel {
    Music,
    Ambient,
    Background,
    Weather,
    Sound,
    Sound2,
    Voice,
}

impl AudioChannel {
    pub fn as_str(&self) -> &'static str {
        match self {
            AudioChannel::Music => "music",
            AudioChannel::Ambient => "ambient",
            AudioChannel::Background => "background",
            AudioChannel::Weather => "weather",
            AudioChannel::Sound => "sound",
            AudioChannel::Sound2 => "sound2",
            AudioChannel::Voice => "voice",
        }
    }
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "music" => Some(AudioChannel::Music),
            "ambient" => Some(AudioChannel::Ambient),
            "background" => Some(AudioChannel::Background),
            "weather" => Some(AudioChannel::Weather),
            "sound" => Some(AudioChannel::Sound),
            "sound2" => Some(AudioChannel::Sound2),
            "voice" => Some(AudioChannel::Voice),
            _ => None,
        }
    }
    /// Channels whose `play` loops by default (music/ambience).
    /// One-shot channels (sound/sound2/voice) play once.
    pub fn loops_by_default(&self) -> bool {
        matches!(
            self,
            AudioChannel::Music
                | AudioChannel::Ambient
                | AudioChannel::Background
                | AudioChannel::Weather
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioAction {
    Play,
    Stop,
    /// Play after the current item on the channel finishes.
    Queue,
}

impl AudioAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            AudioAction::Play => "play",
            AudioAction::Stop => "stop",
            AudioAction::Queue => "queue",
        }
    }
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "play" => Some(AudioAction::Play),
            "stop" => Some(AudioAction::Stop),
            "queue" => Some(AudioAction::Queue),
            _ => None,
        }
    }
}

/// An audio instruction, delivered to the shell as an event. The core
/// never touches audio hardware; the shell maps asset names to files
/// and plays/stops them. Volume is permille (0..=1000) so saves and
/// frame strings stay float-free.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioCue {
    pub channel: AudioChannel,
    pub action: AudioAction,
    pub asset: Option<String>,
    pub volume_permille: u16,
    pub looping: bool,
    pub fade_ms: u32,
    /// Ren'Py `if_changed`: do not restart if already playing.
    pub if_changed: bool,
}

impl AudioCue {
    pub fn play(channel: AudioChannel, asset: impl Into<String>) -> Self {
        AudioCue {
            channel,
            action: AudioAction::Play,
            asset: Some(asset.into()),
            volume_permille: 1000,
            looping: channel.loops_by_default(),
            fade_ms: 0,
            if_changed: false,
        }
    }
    pub fn music(asset: impl Into<String>) -> Self { Self::play(AudioChannel::Music, asset) }
    pub fn sound(asset: impl Into<String>) -> Self { Self::play(AudioChannel::Sound, asset) }
    pub fn stop(channel: AudioChannel) -> Self {
        AudioCue {
            channel,
            action: AudioAction::Stop,
            asset: None,
            volume_permille: 1000,
            looping: false,
            fade_ms: 0,
            if_changed: false,
        }
    }
    pub fn with_fade(mut self, fade_ms: u32) -> Self { self.fade_ms = fade_ms; self }
    pub fn with_volume(mut self, permille: u16) -> Self {
        self.volume_permille = permille.min(1000);
        self
    }
    pub fn looping(mut self, looping: bool) -> Self { self.looping = looping; self }

    /// Shell wire format for one cue:
    /// `channel:action:asset:volume_permille:loop:fade_ms`.
    /// Asset names must not contain `:`/`;` (true for the game's
    /// `music/…`/`sounds/…` paths; verified over the subset data).
    pub fn encode(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}",
            self.channel.as_str(),
            self.action.as_str(),
            self.asset.as_deref().unwrap_or(""),
            self.volume_permille,
            if self.looping { 1 } else { 0 },
            self.fade_ms
        )
    }
}

/// `;`-joined [`AudioCue::encode`] list; empty string = no cues.
/// This is both `Frame::encode` field 8 and the drain-audio reply
/// shells consume after each frame (draining is what stops the
/// same cue being delivered again on the next frame).
pub fn encode_cues(cues: &[AudioCue]) -> String {
    cues.iter().map(AudioCue::encode).collect::<Vec<_>>().join(";")
}
