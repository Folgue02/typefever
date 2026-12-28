//! Things the game asks the server for (ranked, leaderboards, ghosts, the
//! daily challenge), and the answers.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::types::text_or_number;
use crate::modes::GameMode;
use crate::race::Input;
use crate::replay::Replay;

/// The most friends a friends leaderboard takes.
pub const MAX_FRIENDS: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Before a ranked countdown: gives the text everyone races on.
    JoinMatch { match_id: String, mode: GameMode },
    /// A ranked match's result; ask again until it's settled.
    Match { match_id: String },
    /// Your ranked rating.
    Rating,
    Board(GameMode),
    /// You and these Steam ids.
    FriendsBoard { mode: GameMode, steam_ids: Vec<u64> },
    DailyBoard,
    RankedBoard,
    /// Someone's race at about this speed.
    Ghost { mode: GameMode, near: f64 },
    Replay { race_id: String },
    Daily,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    JoinedMatch(JoinedMatch),
    Match(MatchState),
    Rating(Rating),
    Board(Board),
    RankedBoard(RankedBoard),
    Replay(RemoteReplay),
    Daily(Daily),
}

/// Why there's no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum NoAnswer {
    /// No connection, no Steam ticket, or the server is having trouble.
    Offline,
    /// This version of the game is too old for the server.
    Outdated,
    /// The server said no, with its code ("GHOST_NOT_FOUND").
    Refused(String),
}

impl Ask {
    /// Path, and body for a POST (None is a GET). None if an id has
    /// characters an id can't have: match ids come from other players.
    pub(super) fn request(&self) -> Option<(String, Option<String>)> {
        let get = |path: String| Some((path, None));
        match self {
            Self::JoinMatch { match_id, mode } => {
                let body = serde_json::json!({ "mode": mode.id() }).to_string();
                Some((format!("/v1/ranked/matches/{}/join", id(match_id)?), Some(body)))
            }
            Self::Match { match_id } => get(format!("/v1/ranked/matches/{}", id(match_id)?)),
            Self::Rating => get("/v1/players/me/rating".into()),
            Self::Board(mode) => get(format!("/v1/leaderboards/{}", mode.id())),
            Self::FriendsBoard { mode, steam_ids } => {
                #[derive(Serialize)]
                #[serde(rename_all = "camelCase")]
                struct Friends {
                    steam_ids: Vec<String>,
                }
                let ids = steam_ids.iter().take(MAX_FRIENDS).map(u64::to_string).collect();
                let body = serde_json::to_string(&Friends { steam_ids: ids }).ok()?;
                Some((format!("/v1/leaderboards/{}/friends", mode.id()), Some(body)))
            }
            Self::DailyBoard => get("/v1/daily/leaderboard".into()),
            Self::RankedBoard => get("/v1/leaderboards/ranked".into()),
            Self::Ghost { mode, near } => get(format!("/v1/ghosts?mode={}&near={near:.1}", mode.id())),
            Self::Replay { race_id } => get(format!("/v1/races/{}/replay", id(race_id)?)),
            Self::Daily => get("/v1/daily".into()),
        }
    }

    /// Reads the server's answer to this question. None if it makes no sense.
    pub(super) fn read(&self, body: &str) -> Option<Answer> {
        fn json<T: DeserializeOwned>(body: &str) -> Option<T> {
            serde_json::from_str(body).ok()
        }
        Some(match self {
            Self::JoinMatch { .. } => Answer::JoinedMatch(json(body)?),
            Self::Match { .. } => Answer::Match(json(body)?),
            Self::Rating => Answer::Rating(json(body)?),
            Self::Board(_) | Self::FriendsBoard { .. } | Self::DailyBoard => Answer::Board(json(body)?),
            Self::RankedBoard => Answer::RankedBoard(json(body)?),
            Self::Ghost { .. } | Self::Replay { .. } => Answer::Replay(json(body)?),
            Self::Daily => Answer::Daily(json(body)?),
        })
    }
}

/// `s`, if it's safe to put in a path.
fn id(s: &str) -> Option<&str> {
    (!s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then_some(s)
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinedMatch {
    pub match_id: String,
    pub mode: String,
    pub text: String,
    pub time_limit: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchState {
    pub settled: bool,
    pub entries: Vec<MatchEntry>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchEntry {
    /// None until the match is settled, like `rating`.
    pub place: Option<u32>,
    #[serde(deserialize_with = "text_or_number")]
    pub steam_id: String,
    pub display_name: String,
    /// None for someone who hasn't posted a race.
    pub wpm: Option<f64>,
    pub rating: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Bronze,
    Silver,
    Gold,
    Platinum,
    Diamond,
    /// One added after this version of the game.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    pub rating: f64,
    pub rd: f64,
    /// None during placement.
    pub tier: Option<Tier>,
    pub placement_left: u32,
    pub wins: u32,
    pub races: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Board {
    pub entries: Vec<BoardEntry>,
    /// None if you aren't on it.
    pub you: Option<BoardYou>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardEntry {
    pub place: u32,
    #[serde(deserialize_with = "text_or_number")]
    pub steam_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub wpm: f64,
    pub accuracy: f64,
    #[serde(deserialize_with = "text_or_number")]
    pub race_id: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BoardYou {
    pub place: u32,
    pub wpm: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RankedBoard {
    pub entries: Vec<RankedEntry>,
    pub you: Option<RankedYou>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedEntry {
    pub place: u32,
    #[serde(deserialize_with = "text_or_number")]
    pub steam_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub rating: f64,
    pub tier: Option<Tier>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RankedYou {
    pub place: u32,
    pub rating: f64,
}

/// Today's text, the same for everyone. Races on it go up as `RaceKind::Daily`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Daily {
    /// "2026-12-28", in UTC.
    pub day: String,
    pub mode: String,
    pub text: String,
}

/// Someone's race. Like the game's own replay files, but in camelCase.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteReplay {
    #[serde(deserialize_with = "text_or_number")]
    pub race_id: String,
    #[serde(deserialize_with = "text_or_number")]
    pub steam_id: String,
    pub display_name: String,
    pub version: u32,
    pub timestamp: u64,
    pub mode: String,
    pub text: String,
    pub time_limit: Option<f64>,
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    pub inputs: Vec<Input>,
}

impl RemoteReplay {
    /// To watch or race as a ghost. None if it was made under other race rules.
    pub fn into_replay(self) -> Option<Replay> {
        (self.version == crate::replay::VERSION).then_some(Replay {
            version: self.version,
            timestamp: self.timestamp,
            mode: self.mode,
            name: self.display_name,
            text: self.text,
            time_limit: self.time_limit,
            wpm: self.wpm,
            accuracy: self.accuracy,
            seconds: self.seconds,
            inputs: self.inputs,
        })
    }
}
