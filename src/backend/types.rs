//! JSON that goes to and from typefever-api.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::history::{MATCH_MODE, RaceRecord};
use crate::modes::GameMode;
use crate::race::Input;
use crate::replay::Replay;

pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");

/// How the race was run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RaceKind {
    Solo,
    /// A friends lobby.
    Squad,
    /// A public lobby.
    Casual,
    Ranked,
    /// Today's challenge.
    Daily,
    /// A custom match round.
    Match,
    /// Against a recorded run.
    Ghost,
}

/// `POST /v1/races`: the replay, which the server plays back to check it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaceUpload {
    /// Made once per race, so sending it twice doesn't store it twice.
    pub client_race_id: String,
    pub game_version: String,
    pub kind: RaceKind,
    /// Ranked: the match everyone joined, a UUID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_id: Option<String>,
    /// Replay format (`replay::VERSION`).
    pub version: u32,
    pub timestamp: u64,
    pub mode: String,
    pub text: String,
    pub time_limit: Option<f64>,
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    pub inputs: Vec<Input>,
    /// The round's time ran out before the end of the text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

impl RaceUpload {
    /// None for races the server doesn't take: texts of your own, practice
    /// and lessons.
    pub fn new(kind: RaceKind, match_id: Option<String>, replay: &Replay) -> Option<Self> {
        let counts = matches!(
            GameMode::from_id(&replay.mode),
            Some(GameMode::Classic | GameMode::Words | GameMode::Sprint30 | GameMode::Sprint60)
        );
        (counts && !replay.inputs.is_empty()).then(|| Self {
            client_race_id: random_uuid(),
            game_version: GAME_VERSION.into(),
            kind,
            match_id,
            version: replay.version,
            timestamp: replay.timestamp,
            mode: replay.mode.clone(),
            text: replay.text.clone(),
            time_limit: replay.time_limit,
            wpm: replay.wpm,
            accuracy: replay.accuracy,
            seconds: replay.seconds,
            inputs: replay.inputs.clone(),
            cut: false,
        })
    }
}

/// One of your races, as the server lists them (`GET /v1/players/me/races`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredRace {
    #[serde(deserialize_with = "text_or_number")]
    pub race_id: String,
    pub client_race_id: String,
    /// Text, so a kind added later doesn't spoil the list.
    pub kind: String,
    pub mode: String,
    pub finished_at: u64,
    pub passage: Option<usize>,
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    pub place: Option<u8>,
    pub racers: Option<u8>,
    #[serde(default)]
    pub keys: BTreeMap<char, [u32; 2]>,
}

impl StoredRace {
    pub fn into_record(self) -> RaceRecord {
        RaceRecord {
            id: self.client_race_id,
            sent: true,
            timestamp: self.finished_at,
            passage: self.passage,
            wpm: self.wpm,
            accuracy: self.accuracy,
            seconds: self.seconds,
            // The stats keep these two apart from the mode of their text.
            mode: match self.kind.as_str() {
                "match" => MATCH_MODE.into(),
                "ghost" => GameMode::Ghost.id().into(),
                _ => self.mode,
            },
            place: self.place.zip(self.racers),
            keys: self.keys,
        }
    }
}

/// What the server made of a race.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaceReceipt {
    #[serde(deserialize_with = "text_or_number")]
    pub race_id: String,
    /// It had already been uploaded.
    #[serde(default)]
    pub duplicate: bool,
    #[serde(default)]
    pub flagged: bool,
    #[serde(default)]
    pub personal_best: bool,
    /// What it was stored as: a daily run that came too late is a solo race.
    #[serde(default)]
    pub kind: Option<RaceKind>,
    /// The id the race went up with; filled in by the client.
    #[serde(skip)]
    pub client_race_id: String,
}

/// `POST /v1/auth/steam`
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn<'a> {
    pub ticket: &'a str,
    pub game_version: &'a str,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedIn {
    pub access_token: String,
    pub player: SignedInPlayer,
    #[serde(default)]
    pub min_game_version: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedInPlayer {
    #[serde(deserialize_with = "text_or_number")]
    pub steam_id: String,
}

/// The part of the server's errors (ProblemDetail) the game reads.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Problem {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub detail: String,
}

/// Ids are text in the contract; numbers are read too.
pub(super) fn text_or_number<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Text(String),
        Number(u64),
    }
    Ok(match Id::deserialize(d)? {
        Id::Text(s) => s,
        Id::Number(n) => n.to_string(),
    })
}

/// A version 4 (random) UUID.
pub fn random_uuid() -> String {
    let mut n: u128 = rand::random();
    n = (n & !(0xf << 76)) | (0x4 << 76);
    n = (n & !(0x3 << 62)) | (0x2 << 62);
    let h = format!("{n:032x}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// "1.10.0" is newer than "1.9.2". Missing or odd parts count as 0.
pub fn version_less(a: &str, b: &str) -> bool {
    let parts = |v: &str| {
        let mut n = v.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        [n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0)]
    };
    parts(a) < parts(b)
}
