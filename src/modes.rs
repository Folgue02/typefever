//! Game modes shown in the Play menu.

use egui_phosphor::bold as icon;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameMode {
    Classic,
    Words,
    Sprint30,
    Sprint60,
    Practice,
    Lessons,
    CustomText,
    Ghost,
}

impl GameMode {
    pub const ALL: [GameMode; 8] = [
        Self::Classic,
        Self::Words,
        Self::Sprint30,
        Self::Sprint60,
        Self::Ghost,
        Self::CustomText,
        Self::Practice,
        Self::Lessons,
    ];

    pub fn from_id(id: &str) -> Option<GameMode> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    /// Modes that don't earn points or count toward personal bests: training,
    /// and custom text (any text could be pasted in).
    pub fn is_training(self) -> bool {
        matches!(self, Self::Practice | Self::Lessons | Self::CustomText)
    }

    /// Stored in race history.
    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Words => "words",
            Self::Sprint30 => "sprint30",
            Self::Sprint60 => "sprint60",
            Self::Practice => "practice",
            Self::Lessons => "lessons",
            Self::CustomText => "custom",
            Self::Ghost => "ghost",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic race",
            Self::Words => "Random words",
            Self::Sprint30 => "Sprint 30s",
            Self::Sprint60 => "Sprint 60s",
            Self::Practice => "Weak spots",
            Self::Lessons => "Key lessons",
            Self::CustomText => "Custom text",
            Self::Ghost => "Ghost race",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Classic => "One full passage",
            Self::Words => "Common words, no punctuation",
            Self::Sprint30 => "Type as much as you can",
            Self::Sprint60 => "A full minute of typing",
            Self::Practice => "Drill your worst words",
            Self::Lessons => "Learn to touch type",
            Self::CustomText => "Type your own text",
            Self::Ghost => "Race your best run",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Classic => icon::FLAG_CHECKERED,
            Self::Words => icon::SHUFFLE,
            Self::Sprint30 => icon::LIGHTNING,
            Self::Sprint60 => icon::TIMER,
            Self::Practice => icon::CROSSHAIR,
            Self::Lessons => icon::KEYBOARD,
            Self::CustomText => icon::NOTE_PENCIL,
            Self::Ghost => icon::GHOST,
        }
    }

    /// Longer explanation for the info panel.
    pub fn description(self) -> &'static str {
        match self {
            Self::Classic => {
                "Type a random passage from start to finish. Mistakes must be fixed \
                 before you can move on, so accuracy pays off."
            }
            Self::Words => {
                "A run of common English words in random order, all lowercase and \
                 without punctuation. Pure rhythm, nothing to trip over."
            }
            Self::Sprint30 | Self::Sprint60 => {
                "The clock starts on your first key. Type as far as you can before it \
                 runs out. Only correct characters count toward your speed."
            }
            Self::Practice => {
                "Short drills built from the letters and words you miss most. Words \
                 leave the drill once you type them right a few times in a row."
            }
            Self::Lessons => {
                "Start with a few keys and earn the next one by typing the current set \
                 fast and cleanly. Made-up words keep every new key in play, so the \
                 right finger learns it."
            }
            Self::Ghost => {
                "Race a recording of your fastest run on its own text. Its \
                 progress bar runs next to yours, above the text. To race any other past run, pick \
                 it in Stats and press g."
            }
            Self::CustomText => {
                "Paste or load any text you like and type it at your own pace. Good \
                 for practising the kind of writing you do every day."
            }
        }
    }

    /// Short rule lines for the info panel: (icon, text).
    pub fn rules(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Classic => &[
                (icon::TEXT_ALIGN_LEFT, "One passage, about 30 to 40 words"),
                (icon::ARROW_U_UP_LEFT, "Fix your mistakes to keep going"),
                (icon::CHART_LINE_UP, "Counts toward your stats and level"),
            ],
            Self::Words => &[
                (icon::LIST_NUMBERS, "50 random common words"),
                (icon::TEXT_AA, "No capitals or punctuation"),
                (icon::CHART_LINE_UP, "Counts toward your stats and level"),
            ],
            Self::Sprint30 => &[
                (icon::TIMER, "30 seconds on the clock"),
                (icon::INFINITY, "The text never runs out"),
                (icon::CHART_LINE_UP, "Counts toward your stats and level"),
            ],
            Self::Sprint60 => &[
                (icon::TIMER, "60 seconds on the clock"),
                (icon::INFINITY, "The text never runs out"),
                (icon::CHART_LINE_UP, "Counts toward your stats and level"),
            ],
            Self::Practice => &[
                (icon::TARGET, "Built from your own mistakes"),
                (icon::SHIELD_CHECK, "Never counts toward rank or personal bests"),
            ],
            Self::Lessons => &[
                (icon::KEYBOARD, "New keys unlock as you master the last ones"),
                (icon::TARGET, "Drills lean on your slowest keys"),
                (icon::SHIELD_CHECK, "Never counts toward rank or personal bests"),
            ],
            Self::Ghost => &[
                (icon::GHOST, "Your fastest recorded run races alongside you"),
                (icon::CHART_LINE_UP, "Counts toward your stats and level"),
            ],
            Self::CustomText => &[
                (icon::CLIPBOARD_TEXT, "Paste text or load a file"),
                (icon::SHIELD_CHECK, "Never counts toward rank or personal bests"),
            ],
        }
    }

    /// Why a mode can't be played yet, or None if it can.
    pub fn locked(self) -> Option<&'static str> {
        match self {
            Self::Classic | Self::Words | Self::Sprint30 | Self::Sprint60 | Self::Ghost => None,
            Self::Practice | Self::Lessons | Self::CustomText => Some("Coming soon"),
        }
    }

    /// Time limit in seconds for timed modes.
    pub fn time_limit(self) -> Option<f64> {
        match self {
            Self::Sprint30 => Some(30.0),
            Self::Sprint60 => Some(60.0),
            _ => None,
        }
    }
}

/// Online queues: casual has no rating, ranked matches by skill.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Queue {
    Casual,
    Ranked,
}

/// A menu that holds other entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Singleplayer,
    Training,
    Multiplayer,
    /// Races for your whole squad; shown while you're in one.
    Squad,
    Casual,
    Ranked,
}

/// One item of a Play menu: a mode to start, an online mode, or a sub-menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    Mode(GameMode),
    Online(Queue, GameMode),
    /// A race for everyone in your squad.
    Squad(GameMode),
    /// Teams, rounds and averages (not built yet).
    Custom,
    /// The daily challenge's page. Whether it's open depends on the server.
    Daily,
    Group(Group),
}

impl Group {
    pub fn entries(self) -> &'static [Entry] {
        use Entry::*;
        match self {
            Self::Singleplayer => &[
                Mode(GameMode::Classic),
                Mode(GameMode::Words),
                Mode(GameMode::Sprint30),
                Mode(GameMode::Sprint60),
                Mode(GameMode::Ghost),
                Daily,
                Mode(GameMode::CustomText),
                Group(self::Group::Training),
            ],
            Self::Training => &[Mode(GameMode::Lessons), Mode(GameMode::Practice)],
            Self::Multiplayer => &[Group(self::Group::Casual), Group(self::Group::Ranked)],
            Self::Squad => &[
                Squad(GameMode::Classic),
                Squad(GameMode::Words),
                Squad(GameMode::Sprint30),
                Squad(GameMode::Sprint60),
                Custom,
            ],
            Self::Casual => &[
                Online(Queue::Casual, GameMode::Classic),
                Online(Queue::Casual, GameMode::Words),
                Online(Queue::Casual, GameMode::Sprint30),
                Online(Queue::Casual, GameMode::Sprint60),
            ],
            Self::Ranked => &[Online(Queue::Ranked, GameMode::Classic), Online(Queue::Ranked, GameMode::Sprint60)],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Singleplayer => "Singleplayer",
            Self::Training => "Training",
            Self::Multiplayer => "Multiplayer",
            Self::Squad => "Squad race",
            Self::Casual => "Casual",
            Self::Ranked => "Ranked",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Singleplayer => "Race on your own",
            Self::Training => "Lessons and drills",
            Self::Multiplayer => "Race other people",
            Self::Squad => "Race everyone in your squad",
            Self::Casual => "Quick match with anyone online",
            Self::Ranked => "Race players of your level",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Singleplayer => icon::USER,
            Self::Training => icon::TARGET,
            Self::Multiplayer => icon::USERS_THREE,
            Self::Squad => icon::USERS_THREE,
            Self::Casual => icon::CONFETTI,
            Self::Ranked => icon::SWORD,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Singleplayer => "Classic passages, random words, timed sprints and races against your own past runs.",
            Self::Training => "Key lessons that teach touch typing one key at a time, and drills built from your own mistakes. Training never counts toward rank or personal bests.",
            Self::Multiplayer => "Quick match with anyone online, or ranked races against players of your level. To race friends, invite them to your squad.",
            Self::Squad => "Everyone in your squad races the same text. The leader picks the mode and starts; anyone in a solo race joins the next one.",
            Self::Casual => "Jump into a lobby with anyone online. Vote on the mode, race it three rounds, vote again. No rating, just for fun.",
            Self::Ranked => "Race real players of your level and earn a visible rank. Placement races come first so everyone starts in the right place.",
        }
    }

    pub fn rules(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Squad => &[
                (icon::USERS_THREE, "Everyone gets the same text"),
                (icon::CROWN, "The leader starts each race"),
                (icon::GLOBE, "Needs Steam"),
            ],
            Self::Casual => &[
                (icon::USERS_THREE, "Joins an open lobby, or opens one"),
                (icon::CHECK_SQUARE, "Vote on the mode, 3 rounds each"),
                (icon::SMILEY, "No rating, no skill matching"),
                (icon::GLOBE, "Needs Steam"),
            ],
            Self::Ranked => &[
                (icon::USERS_THREE, "Real players only, never hidden bots"),
                (icon::RANKING, "Visible tiers from Bronze to Diamond"),
                (icon::GLOBE, "Needs online play"),
            ],
            _ => &[],
        }
    }
}

impl Entry {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mode(m) | Self::Online(_, m) | Self::Squad(m) => m.label(),
            Self::Custom => "Custom match",
            Self::Daily => "Daily challenge",
            Self::Group(g) => g.label(),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Mode(m) | Self::Online(_, m) | Self::Squad(m) => m.hint(),
            Self::Custom => "Teams, rounds and averages",
            Self::Daily => "One text for everyone",
            Self::Group(g) => g.hint(),
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Mode(m) | Self::Online(_, m) | Self::Squad(m) => m.glyph(),
            Self::Custom => icon::SWORD,
            Self::Daily => icon::CALENDAR_CHECK,
            Self::Group(g) => g.glyph(),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Mode(m) | Self::Online(_, m) | Self::Squad(m) => m.description(),
            Self::Custom => "Split your squad into two teams and play a set of rounds. Everyone types the same text each round, and the team with the higher average speed takes it.",
            Self::Daily => "Everyone in the world races the same text today. See where you stand, watch the fastest runs, and come back tomorrow for a new one.",
            Self::Group(g) => g.description(),
        }
    }

    pub fn rules(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Mode(m) => m.rules(),
            Self::Online(q, _) => Group::from(q).rules(),
            Self::Squad(_) => Group::Squad.rules(),
            Self::Custom => &[
                (icon::USERS_THREE, "Two teams, set up by the leader"),
                (icon::FLAG_CHECKERED, "1 to 15 rounds of passages, words or sprints"),
                (icon::TROPHY, "Higher team average takes the round"),
            ],
            Self::Daily => &[
                (icon::REPEAT, "Race it as often as you like"),
                (icon::TROPHY, "Your fastest run counts"),
                (icon::CLOCK, "A new text at midnight UTC"),
                (icon::GLOBE, "Needs Steam and the typefever server"),
            ],
            Self::Group(g) => g.rules(),
        }
    }

    /// Why it can't be played yet. Groups are never locked themselves.
    pub fn locked(self) -> Option<&'static str> {
        match self {
            Self::Mode(m) => m.locked(),
            Self::Online(Queue::Casual, _) => None,
            Self::Online(Queue::Ranked, _) => Some("Coming later"),
            Self::Squad(_) => None,
            Self::Custom | Self::Daily => None,
            Self::Group(_) => None,
        }
    }
}

impl From<Queue> for Group {
    fn from(q: Queue) -> Self {
        match q {
            Queue::Casual => Group::Casual,
            Queue::Ranked => Group::Ranked,
        }
    }
}
