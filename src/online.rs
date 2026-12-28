//! Online play through Steam: lobbies, invites and race messages.
//!
//! A lobby is the squad: friends join it by invite, by code or from the
//! Steam friends list, and its owner (the host) starts races. Race messages
//! go peer to peer through Steam's relays (`NetworkingMessages`), so nobody's
//! IP address is exposed and no server of our own is needed.
//!
//! Until typefever has its own Steam app id, it runs as Valve's public test
//! app 480 ("Spacewar"): free, and enough for testing with friends. Lobbies
//! are tagged with `game = typefever` so others testing on 480 never match us.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use steamworks::{
    CallbackHandle, Client, GameLobbyJoinRequested, GameRichPresenceJoinRequested, LobbyId, LobbyKey,
    LobbyListFilter, LobbyType, PersonaStateChange, SteamId, StringFilter, StringFilterKind,
    TicketForWebApiResponse,
    networking_types::{NetworkingIdentity, SendFlags},
};

/// Valve's shared test app. Replace with our own app id once we have one.
pub const APP_ID: u32 = 480;
/// Bumped when messages change; players on other versions can't join.
pub const PROTOCOL: u32 = 7;
pub const MAX_MEMBERS: u32 = 8;
const GAME_TAG: &str = "typefever";
/// Networking channel for race messages.
const CHANNEL: u32 = 0;
/// Who our sign-in tickets are for; the backend checks the same name.
const TICKET_IDENTITY: &str = "typefever-api";

/// Messages between racers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Msg {
    /// Sent on joining and to newcomers, so Steam opens the peer-to-peer
    /// session before a race needs it.
    Hello,
    /// From the host: everyone races `text`, starting after the countdown.
    /// `racers` are who takes part: members in a solo race sit it out.
    /// `round` is set for custom match rounds.
    Start {
        race: u32,
        mode: String,
        text: String,
        time_limit: Option<f64>,
        racers: Vec<u64>,
        #[serde(default)]
        round: Option<crate::custom::Round>,
        /// Set for casual lobby rounds.
        #[serde(default)]
        set: Option<crate::casual::SetRound>,
    },
    /// Casual lobbies, from whoever runs the clock: the vote is open for
    /// `left` more seconds. Repeated every second, for newcomers.
    Ballot { ballot: crate::casual::Ballot, left: f64 },
    /// Casual lobbies: the next round (or vote) starts in `left` seconds.
    NextRound { left: f64 },
    /// A chat line, to everyone in the lobby.
    Chat { text: String },
    /// From the leader: the custom match `id` is over before all its rounds.
    EndMatch { id: u32 },
    /// From the host: how a custom match round went.
    RoundOver { id: u32, result: crate::custom::RoundResult },
    /// From every racer, a few times a second, and once more on finishing.
    Progress { race: u32, typed: u32, wpm: f32, done: Option<Finish> },
    /// You stopped racing `race` (Esc or leaving): the others mark you as left.
    Quit { race: u32 },
    /// From the leader: `who` has to leave the squad.
    Kick { who: u64 },
    /// Asks for the receiver's profile, to view or compare it.
    ProfileRequest,
    /// Answer to `ProfileRequest`.
    Profile(Box<crate::profile::Profile>),
    /// "Still here", every `HEARTBEAT` seconds from the network thread.
    /// Steam can list a player for a while after their game died; whoever
    /// stays silent for `GONE_AFTER` seconds is treated as gone.
    Here,
}

/// Seconds between "still here" messages.
pub const HEARTBEAT: f64 = 2.0;
/// Seconds of silence after which a listed player counts as gone.
pub const GONE_AFTER: f64 = 8.0;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Finish {
    pub wpm: f32,
    pub accuracy: f32,
    pub seconds: f32,
    #[serde(default)]
    pub errors: u32,
    /// Speed counting every keystroke, mistakes included.
    #[serde(default)]
    pub raw: f32,
    /// How steady the speed was, 0..100.
    #[serde(default)]
    pub consistency: f32,
}

impl Finish {
    pub fn of(r: &crate::race::RaceResult) -> Self {
        Self { wpm: r.wpm as f32, accuracy: r.accuracy as f32, seconds: r.seconds as f32, errors: r.errors, raw: r.raw_wpm() as f32, consistency: r.consistency() as f32 }
    }
}

/// Someone on your Steam friends list, for the invite list.
#[derive(Clone, Debug)]
pub struct Friend {
    pub id: u64,
    pub name: String,
    pub online: bool,
    /// Running typefever (or anything else on our app id) right now.
    pub in_game: bool,
    /// The lobby they're in, when it can be joined.
    pub lobby: Option<u64>,
    /// What they're doing in typefever ("In a squad (2/8)", ...).
    pub activity: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Member {
    pub id: u64,
    pub name: String,
    pub level: Option<u32>,
    /// In a solo race right now.
    pub busy: bool,
    /// Casual lobbies: their vote, as (ballot id, mode).
    pub vote: Option<(u32, String)>,
    /// Casual lobbies: their wpm in the last round they raced.
    pub last: Option<f32>,
    /// Their recent average speed (last races), for balancing teams.
    pub recent: Option<f32>,
}

/// What happened since the last `poll`.
#[derive(Debug)]
pub enum Event {
    /// You're in a lobby now (created or joined).
    Entered,
    /// Creating, finding or joining a lobby failed.
    Failed(String),
    Joined(String),
    /// Steam id and name.
    Left(u64, String),
    /// You became the host because the old one left.
    NowHost,
    /// From, message, and how many seconds ago it arrived (it may wait for
    /// a frame while the window is hidden).
    Message(u64, Msg, f64),
    /// The ticket asked for with `request_ticket`, in hex.
    Ticket(String),
}

/// Lobby visibility: friends by invite, or anyone through quick match.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Visibility {
    Friends,
    Public,
}

/// Results of Steam calls, pushed from callbacks.
enum Pending {
    Created(Result<LobbyId, String>, Visibility, String),
    Entered(Result<LobbyId, ()>),
    Found(Vec<LobbyId>, String),
    Join(LobbyId),
    Persona(u64),
    /// A sign-in ticket for the backend, in hex.
    Ticket(Result<String, String>),
}

/// Peer messages read by the background thread: (from, bytes, when).
type Inbox = Arc<Mutex<Vec<(u64, Vec<u8>, Instant)>>>;

struct Steam {
    client: Client,
    me: SteamId,
    pending: Arc<Mutex<Vec<Pending>>>,
    _callbacks: Vec<CallbackHandle>,
    /// Messages received by the background thread: (from, bytes, when).
    inbox: Inbox,
    /// Tells the background thread to stop.
    stop: Arc<AtomicBool>,
    /// Everyone else Steam lists in the lobby: the background thread tells
    /// them we're still here.
    peers: Arc<Mutex<Vec<u64>>>,
}

/// Reads peer messages as they arrive, even while the window is hidden and
/// gets no frames, so their arrival time is known (race countdowns count
/// from it). Also sends the heartbeat, for the same reason: a minimised game
/// is still in the lobby.
fn spawn_receiver(client: Client, inbox: Inbox, stop: Arc<AtomicBool>, peers: Arc<Mutex<Vec<u64>>>) {
    std::thread::spawn(move || {
        let here = serde_json::to_vec(&Msg::Here).unwrap_or_default();
        let mut last_here = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            if last_here.elapsed().as_secs_f64() >= HEARTBEAT {
                last_here = Instant::now();
                let flags = SendFlags::UNRELIABLE_NO_DELAY | SendFlags::AUTO_RESTART_BROKEN_SESSION;
                for &id in peers.lock().unwrap().iter() {
                    let peer = NetworkingIdentity::new_steam_id(SteamId::from_raw(id));
                    let _ = client.networking_messages().send_message_to_user(peer, flags, &here, CHANNEL);
                }
            }
            let got = client.networking_messages().receive_messages_on_channel(CHANNEL, 64);
            if !got.is_empty() {
                let now = Instant::now();
                let mut inbox = inbox.lock().unwrap();
                for m in got {
                    if let Some(from) = m.identity_peer().steam_id().map(|id| id.raw()) {
                        inbox.push((from, m.data().to_vec(), now));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    });
}

pub struct Online {
    steam: Option<Steam>,
    /// Why online play is off, when it is.
    why_off: String,
    /// Without Steam, in tests: who you are to a server on this computer.
    test_id: u64,
    lobby: Option<LobbyId>,
    visibility: Visibility,
    owner: u64,
    members: Vec<Member>,
    /// Creating, searching or joining.
    busy: bool,
    /// The player cancelled the search or join in progress: its results are dropped.
    cancelled: bool,
    /// Avatars that changed since the app last loaded them.
    avatar_changed: Vec<u64>,
    /// Debug screenshots: a made-up lobby, no Steam.
    /// Everyone Steam lists in the lobby, heard from lately or not.
    listed: Vec<u64>,
    /// When each listed player was last heard from (or first listed).
    seen: HashMap<u64, Instant>,
    fake: bool,
    /// The last sign-in ticket asked for, to cancel it when it's replaced.
    ticket: Option<steamworks::AuthTicket>,
    /// Lobby data of the made-up lobby.
    fake_data: std::collections::HashMap<String, String>,
}

impl Online {
    pub fn start() -> Self {
        let client = match Client::init_app(APP_ID) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("typefever: Steam is not available: {e}");
                return Self::offline("Steam isn't running. To play online, start Steam and then restart typefever");
            }
        };
        let me = client.user().steam_id();
        let pending: Arc<Mutex<Vec<Pending>>> = Arc::default();
        let push = |p: &Arc<Mutex<Vec<Pending>>>| {
            let p = p.clone();
            move |item| p.lock().unwrap().push(item)
        };
        let callbacks = vec![
            {
                let push = push(&pending);
                client.register_callback(move |c: GameLobbyJoinRequested| push(Pending::Join(c.lobby_steam_id)))
            },
            {
                let push = push(&pending);
                client.register_callback(move |c: GameRichPresenceJoinRequested| {
                    if let Some(id) = parse_connect(&c.connect) {
                        push(Pending::Join(id));
                    }
                })
            },
            {
                let push = push(&pending);
                client.register_callback(move |c: PersonaStateChange| push(Pending::Persona(c.steam_id.raw())))
            },
            {
                let push = push(&pending);
                client.register_callback(move |c: TicketForWebApiResponse| {
                    // The ticket comes in a fixed-size buffer; only the first `ticket_len` bytes count.
                    let len = usize::try_from(c.ticket_len).unwrap_or(0);
                    let hex = c.ticket.iter().take(len).map(|b| format!("{b:02x}")).collect();
                    push(Pending::Ticket(c.result.map(|()| hex).map_err(|e| e.to_string())));
                })
            },
        ];
        // Connect to Steam's relays now, not when the first race starts.
        client.networking_utils().init_relay_network_access();
        // Peers can only message us while we share a lobby; messages from
        // anyone else are dropped in `poll`.
        client.networking_messages().session_request_callback(|req| {
            req.accept();
        });
        // Launched from an invite while the game was closed.
        let args: Vec<String> = std::env::args().collect();
        if let Some(id) = args.windows(2).find(|w| w[0] == "+connect_lobby").and_then(|w| w[1].parse().ok()) {
            pending.lock().unwrap().push(Pending::Join(LobbyId::from_raw(id)));
        }
        let inbox: Inbox = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let peers: Arc<Mutex<Vec<u64>>> = Arc::default();
        spawn_receiver(client.clone(), inbox.clone(), stop.clone(), peers.clone());
        let mut online = Self::offline("");
        online.steam = Some(Steam { client, me, pending, _callbacks: callbacks, inbox, stop, peers });
        online
    }

    /// No Steam, but a server in development takes you for `id`.
    pub fn offline_as(id: u64) -> Self {
        let mut online = Self::offline("Online play is turned off (TYPEFEVER_TEST_STEAM_ID)");
        online.test_id = id;
        online
    }

    pub fn offline(why: &str) -> Self {
        Self {
            steam: None,
            why_off: why.into(),
            test_id: 0,
            lobby: None,
            visibility: Visibility::Friends,
            owner: 0,
            members: Vec::new(),
            busy: false,
            cancelled: false,
            avatar_changed: Vec::new(),
            listed: Vec::new(),
            seen: HashMap::new(),
            fake: false,
            ticket: None,
            fake_data: Default::default(),
        }
    }

    /// Debug builds: a made-up lobby for screenshots. Nothing goes online.
    pub fn fake(me: &str) -> Self {
        let names = [me, "Marta", "kenji_types", "Olu"];
        let mut online = Self::offline("");
        online.lobby = Some(LobbyId::from_raw(109775241046190781));
        online.owner = 1;
        online.members = names
            .iter()
            .enumerate()
            .map(|(i, n)| Member {
                id: i as u64 + 1,
                name: n.to_string(),
                level: Some([12, 30, 7, 19][i]),
                busy: i == 2,
                vote: None,
                last: None,
                recent: Some([102.0, 121.0, 88.0, 85.0][i]),
            })
            .collect();
        online.fake = true;
        online
    }

    /// None when online play works, else why not.
    pub fn unavailable(&self) -> Option<&str> {
        (self.steam.is_none() && !self.fake).then_some(self.why_off.as_str())
    }

    pub fn me(&self) -> u64 {
        match &self.steam {
            Some(s) => s.me.raw(),
            None if self.fake => 1,
            None => self.test_id,
        }
    }

    /// Your Steam name.
    pub fn my_name(&self) -> Option<String> {
        self.steam.as_ref().map(|s| s.client.friends().name()).filter(|n| !n.is_empty())
    }

    /// A made-up lobby for test screens.
    pub fn is_fake(&self) -> bool {
        self.fake
    }

    pub fn in_lobby(&self) -> bool {
        self.lobby.is_some()
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn is_host(&self) -> bool {
        self.in_lobby() && self.owner == self.me()
    }

    pub fn host(&self) -> u64 {
        self.owner
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// Everyone in the lobby, you included, in join order.
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// Short code friends can paste to join.
    pub fn code(&self) -> Option<String> {
        self.lobby.map(|l| encode_code(l.raw()))
    }

    /// The lobby's mode id, set by the host.
    pub fn lobby_mode(&self) -> Option<String> {
        if self.fake {
            return Some("classic".into());
        }
        let (s, l) = (self.steam.as_ref()?, self.lobby?);
        s.client.matchmaking().lobby_data(l, "mode")
    }

    pub fn set_lobby_mode(&mut self, mode: &str) {
        if let (Some(s), Some(l), true) = (&self.steam, self.lobby, self.is_host()) {
            s.client.matchmaking().set_lobby_data(l, "mode", mode);
        }
    }

    /// A lobby data value (custom match setup and such).
    pub fn lobby_value(&self, key: &str) -> Option<String> {
        if self.fake {
            return self.fake_data.get(key).cloned();
        }
        let (s, l) = (self.steam.as_ref()?, self.lobby?);
        s.client.matchmaking().lobby_data(l, key)
    }

    /// Host: set a lobby data value for everyone.
    pub fn set_lobby_value(&mut self, key: &str, value: &str) {
        if self.fake {
            self.fake_data.insert(key.into(), value.into());
        } else if let (Some(s), Some(l), true) = (&self.steam, self.lobby, self.is_host()) {
            s.client.matchmaking().set_lobby_data(l, key, value);
        }
    }

    /// Whether a race is running, so quick match skips the lobby.
    pub fn set_racing(&mut self, racing: bool) {
        if let (Some(s), Some(l), true) = (&self.steam, self.lobby, self.is_host()) {
            s.client.matchmaking().set_lobby_data(l, "state", if racing { "racing" } else { "open" });
        }
    }

    /// Tell the lobby whether you're in a solo race.
    pub fn set_busy(&mut self, busy: bool) {
        if let (Some(s), Some(l)) = (&self.steam, self.lobby) {
            s.client.matchmaking().set_lobby_member_data(l, "busy", if busy { "1" } else { "" });
        }
    }

    /// Casual lobbies: your vote on `ballot`.
    pub fn set_vote(&mut self, ballot: u32, mode: &str) {
        let me = self.me();
        if self.fake {
            if let Some(m) = self.members.iter_mut().find(|m| m.id == me) {
                m.vote = Some((ballot, mode.to_string()));
            }
        } else if let (Some(s), Some(l)) = (&self.steam, self.lobby) {
            s.client.matchmaking().set_lobby_member_data(l, "vote", &crate::casual::vote_value(ballot, mode));
        }
    }

    /// Casual lobbies: your wpm in the round you just raced.
    pub fn set_last(&mut self, wpm: f32) {
        let me = self.me();
        if self.fake {
            if let Some(m) = self.members.iter_mut().find(|m| m.id == me) {
                m.last = Some(wpm);
            }
        } else if let (Some(s), Some(l)) = (&self.steam, self.lobby) {
            s.client.matchmaking().set_lobby_member_data(l, "last", &format!("{wpm:.0}"));
        }
    }

    /// Test screens: fill in the made-up lobby's votes and last wpm.
    pub fn fake_casual(&mut self, votes: &[Option<(u32, &str)>], last: &[Option<f32>]) {
        for (i, m) in self.members.iter_mut().enumerate() {
            m.vote = votes.get(i).copied().flatten().map(|(b, s)| (b, s.to_string()));
            m.last = last.get(i).copied().flatten();
            m.busy = false;
        }
        self.visibility = Visibility::Public;
    }

    /// Debug builds: everyone but you leaves the made-up lobby.
    pub fn fake_alone(&mut self) {
        self.members.truncate(1);
    }

    /// Tell the lobby your level, progress to the next one and recent speed.
    pub fn set_level(&mut self, level: u32, progress: f32, recent: Option<f32>) {
        if let (Some(s), Some(l)) = (&self.steam, self.lobby) {
            let mm = s.client.matchmaking();
            mm.set_lobby_member_data(l, "level", &level.to_string());
            mm.set_lobby_member_data(l, "xp", &format!("{progress:.2}"));
            mm.set_lobby_member_data(l, "wpm", &recent.map_or(String::new(), |w| format!("{w:.0}")));
        }
    }

    /// Make a lobby and enter it as host.
    pub fn create(&mut self, visibility: Visibility, mode: &str) {
        if self.steam.is_none() {
            return;
        }
        self.leave();
        let Some(s) = &self.steam else { return };
        self.busy = true;
        self.cancelled = false;
        let pending = s.pending.clone();
        let mode = mode.to_string();
        let ty = if visibility == Visibility::Public { LobbyType::Public } else { LobbyType::FriendsOnly };
        s.client.matchmaking().create_lobby(ty, MAX_MEMBERS, move |r| {
            pending.lock().unwrap().push(Pending::Created(r.map_err(|e| e.to_string()), visibility, mode));
        });
    }

    /// Quick match: join an open public lobby of `mode`, or make one.
    /// The current lobby is left only once the new one has let you in.
    pub fn quick_match(&mut self, mode: &str) {
        let Some(s) = &self.steam else { return };
        self.busy = true;
        self.cancelled = false;
        let mm = s.client.matchmaking();
        let version = PROTOCOL.to_string();
        mm.set_lobby_list_filter(LobbyListFilter {
            string: Some(vec![
                StringFilter(LobbyKey::new("game"), GAME_TAG, StringFilterKind::Equal),
                StringFilter(LobbyKey::new("v"), &version, StringFilterKind::Equal),
                StringFilter(LobbyKey::new("mode"), mode, StringFilterKind::Equal),
                StringFilter(LobbyKey::new("state"), "open", StringFilterKind::Equal),
            ]),
            open_slots: Some(1),
            count: Some(20),
            ..Default::default()
        });
        let pending = s.pending.clone();
        let mode = mode.to_string();
        mm.request_lobby_list(move |r| {
            pending.lock().unwrap().push(Pending::Found(r.unwrap_or_default(), mode));
        });
    }

    pub fn join(&mut self, lobby: u64) {
        if self.steam.is_none() || self.lobby.map(|l| l.raw()) == Some(lobby) {
            return;
        }
        // Stay in the current lobby until the new one lets you in (see
        // `entered`), so a bad code or a full lobby doesn't leave you alone.
        let Some(s) = &self.steam else { return };
        self.busy = true;
        self.cancelled = false;
        let pending = s.pending.clone();
        s.client.matchmaking().join_lobby(LobbyId::from_raw(lobby), move |r| {
            pending.lock().unwrap().push(Pending::Entered(r));
        });
    }

    /// Join from a code typed or pasted by the player.
    pub fn join_code(&mut self, code: &str) -> bool {
        match decode_code(code) {
            Some(id) => {
                self.join(id);
                true
            }
            None => false,
        }
    }

    /// Stop a search, create or join in progress. A lobby it gets into anyway
    /// is left straight away; the lobby you're in (if any) is kept.
    pub fn cancel(&mut self) {
        if self.busy {
            self.busy = false;
            self.cancelled = true;
        }
    }

    pub fn leave(&mut self) {
        if self.fake {
            self.lobby = None;
            self.members.clear();
            return;
        }
        if let (Some(s), Some(l)) = (&self.steam, self.lobby.take()) {
            s.client.matchmaking().leave_lobby(l);
            s.client.friends().set_rich_presence("connect", None);
        }
        self.members.clear();
        self.listed.clear();
        self.seen.clear();
        if let Some(s) = &self.steam {
            s.peers.lock().unwrap().clear();
        }
        self.owner = 0;
    }

    /// Whether Steam's overlay is in the game. Steam only adds it to games
    /// it launches itself, so it's usually missing during development.
    pub fn overlay(&self) -> bool {
        self.steam.as_ref().is_some_and(|s| s.client.utils().is_overlay_enabled())
    }

    /// Open Steam's own invite dialog (needs the overlay).
    pub fn invite_dialog(&self) {
        if let (Some(s), Some(l)) = (&self.steam, self.lobby) {
            s.client.friends().activate_invite_dialog(l);
        }
    }

    /// Your Steam friends: in-game first, then online, then offline, by name.
    pub fn friends(&self) -> Vec<Friend> {
        if self.fake {
            let names = ["Aiko", "Eli", "Bram", "Chidi", "Dana", "Femi", "Gus", "Hana", "Ivo", "Jun", "Kai", "Lea", "Mo", "Nia"];
            return names
                .iter()
                .enumerate()
                .map(|(i, n)| Friend {
                    id: 10 + i as u64,
                    name: n.to_string(),
                    online: i < 11,
                    in_game: i < 2,
                    lobby: (i == 0).then_some(55),
                    activity: [Some("In a squad (2/8)"), Some("Racing solo")].get(i).copied().flatten().map(String::from),
                })
                .collect();
        }
        let Some(s) = &self.steam else { return Vec::new() };
        let our_app = s.client.utils().app_id().0;
        let mut list: Vec<Friend> = s
            .client
            .friends()
            .get_friends(steamworks::FriendFlags::IMMEDIATE)
            .into_iter()
            .map(|f| {
                let game = f.game_played().filter(|g| g.game.app_id().0 == our_app);
                let in_game = game.is_some();
                // Our rich presence names their lobby; Steam's own field is
                // a fallback.
                let lobby = in_game
                    .then(|| f.rich_presence("connect").and_then(|c| parse_connect(&c)).map(|l| l.raw()))
                    .flatten()
                    .or_else(|| game.map(|g| g.lobby.raw()).filter(|&l| l != 0));
                Friend {
                    id: f.id().raw(),
                    name: f.nick_name().unwrap_or_else(|| f.name()),
                    online: !matches!(f.state(), steamworks::FriendState::Offline),
                    in_game,
                    lobby,
                    activity: if in_game { f.rich_presence("tf").filter(|a| !a.is_empty()) } else { None },
                }
            })
            .filter(|f| !self.members.iter().any(|m| m.id == f.id))
            .collect();
        list.sort_by_key(|f| (!f.in_game, !f.online, f.name.to_lowercase()));
        list
    }

    /// The lobby you're in.
    pub fn lobby_id(&self) -> Option<u64> {
        self.lobby.map(|l| l.raw())
    }

    /// Tell friends what you're doing (shown in their typefever).
    pub fn set_activity(&self, activity: &str) {
        if let Some(s) = &self.steam {
            s.client.friends().set_rich_presence("tf", Some(activity));
        }
    }

    /// Send a friend a Steam invite to your lobby. It shows up in their
    /// Steam chat; accepting joins the lobby if their game is open.
    pub fn invite_friend(&self, id: u64) {
        if let (Some(s), Some(l)) = (&self.steam, self.lobby) {
            s.client.friends().get_friend(SteamId::from_raw(id)).invite_user_to_game(&format!("+connect_lobby {}", l.raw()));
        }
    }

    /// Send to everyone else in the lobby.
    pub fn send(&self, msg: &Msg, reliable: bool) {
        let me = self.me();
        let ids: Vec<u64> = if self.fake { self.members.iter().map(|m| m.id).collect() } else { self.listed.clone() };
        for id in ids {
            if id != me {
                self.send_to(id, msg, reliable);
            }
        }
    }

    /// Send to one member.
    pub fn send_to(&self, to: u64, msg: &Msg, reliable: bool) {
        // Profiles also go to friends outside the lobby.
        let direct = matches!(msg, Msg::ProfileRequest | Msg::Profile(_));
        let Some(s) = &self.steam else { return };
        if !direct && !self.in_lobby() {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(msg) else { return };
        let flags = if reliable { SendFlags::RELIABLE } else { SendFlags::UNRELIABLE_NO_DELAY }
            | SendFlags::AUTO_RESTART_BROKEN_SESSION;
        let peer = NetworkingIdentity::new_steam_id(SteamId::from_raw(to));
        if let Err(e) = s.client.networking_messages().send_message_to_user(peer, flags, &bytes, CHANNEL) {
            eprintln!("typefever: could not send to {to}: {e}");
        }
    }

    /// Make a friends lobby if you're in none, so there's something to
    /// invite into. A squad of one is just you.
    pub fn ensure_lobby(&mut self) {
        if !self.in_lobby() && !self.busy && self.steam.is_some() {
            self.create(Visibility::Friends, "classic");
        }
    }

    /// Leader: remove `who` and keep them from joining again.
    pub fn kick(&mut self, who: u64) {
        if !self.is_host() || who == self.me() {
            return;
        }
        if let (Some(s), Some(l)) = (&self.steam, self.lobby) {
            let mm = s.client.matchmaking();
            let mut banned = mm.lobby_data(l, "banned").unwrap_or_default();
            if !banned.is_empty() {
                banned.push(',');
            }
            banned.push_str(&who.to_string());
            mm.set_lobby_data(l, "banned", &banned);
        }
        self.send_to(who, &Msg::Kick { who }, true);
        if self.fake {
            self.members.retain(|m| m.id != who);
        }
    }

    /// Leader: hand leadership to `who`.
    pub fn make_leader(&mut self, who: u64) {
        if !self.is_host() || who == self.me() {
            return;
        }
        if self.fake {
            self.owner = who;
            return;
        }
        if let (Some(_), Some(l)) = (&self.steam, self.lobby) {
            // Not wrapped by the steamworks crate; same call it makes elsewhere.
            unsafe {
                let mm = steamworks_sys::SteamAPI_SteamMatchmaking_v009();
                steamworks_sys::SteamAPI_ISteamMatchmaking_SetLobbyOwner(mm, l.raw(), who);
            }
        }
    }

    /// 64×64 RGBA avatar, once Steam has it.
    pub fn avatar(&self, id: u64) -> Option<Vec<u8>> {
        let s = self.steam.as_ref()?;
        s.client.friends().get_friend(SteamId::from_raw(id)).medium_avatar()
    }

    /// Avatars that changed; load them again.
    pub fn take_avatar_changes(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.avatar_changed)
    }

    /// Asks Steam for a ticket that proves to the backend who you are.
    /// It arrives later as `Event::Ticket`.
    pub fn request_ticket(&mut self) {
        let Some(s) = &self.steam else { return };
        let user = s.client.user();
        if let Some(old) = self.ticket.take() {
            user.cancel_authentication_ticket(old);
        }
        self.ticket = Some(user.authentication_session_ticket_for_webapi(TICKET_IDENTITY));
    }

    /// Run Steam callbacks and collect what happened. Call every frame.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        let Some(s) = &self.steam else { return events };
        s.client.run_callbacks();
        let pending = std::mem::take(&mut *s.pending.lock().unwrap());
        for p in pending {
            self.handle(p, &mut events);
        }
        self.refresh(&mut events);
        self.receive(&mut events);
        // Say hello to anyone new, so the session is up before the race.
        if events.iter().any(|e| matches!(e, Event::Entered | Event::Joined(_))) {
            self.send(&Msg::Hello, true);
        }
        events
    }

    fn handle(&mut self, p: Pending, events: &mut Vec<Event>) {
        let Some(s) = &self.steam else { return };
        let mm = s.client.matchmaking();
        if self.cancelled {
            match p {
                Pending::Created(Ok(l), ..) | Pending::Entered(Ok(l)) => {
                    if self.lobby != Some(l) {
                        mm.leave_lobby(l);
                    }
                    return;
                }
                Pending::Created(..) | Pending::Found(..) | Pending::Entered(_) => return,
                // A new request from Steam (a friend's invite) ends the cancel.
                Pending::Join(_) => self.cancelled = false,
                Pending::Persona(_) | Pending::Ticket(_) => {}
            }
        }
        match p {
            Pending::Created(Ok(l), visibility, mode) => {
                mm.set_lobby_data(l, "game", GAME_TAG);
                mm.set_lobby_data(l, "v", &PROTOCOL.to_string());
                mm.set_lobby_data(l, "mode", &mode);
                mm.set_lobby_data(l, "state", "open");
                mm.set_lobby_data(l, "vis", if visibility == Visibility::Public { "public" } else { "friends" });
                self.visibility = visibility;
                self.entered(l, events);
            }
            Pending::Created(Err(e), ..) => {
                self.busy = false;
                events.push(Event::Failed(format!("Couldn't make a lobby ({e})")));
            }
            Pending::Found(lobbies, mode) => match lobbies.first() {
                Some(l) => self.join(l.raw()),
                None => self.create(Visibility::Public, &mode),
            },
            Pending::Entered(Ok(l)) => {
                let ours = mm.lobby_data(l, "game").as_deref() == Some(GAME_TAG);
                let version = mm.lobby_data(l, "v").and_then(|v| v.parse::<u32>().ok());
                let banned = mm.lobby_data(l, "banned").unwrap_or_default();
                if banned.split(',').any(|id| id == s.me.raw().to_string()) {
                    mm.leave_lobby(l);
                    self.busy = false;
                    events.push(Event::Failed("You were removed from that squad".into()));
                    return;
                }
                if !ours || version != Some(PROTOCOL) {
                    mm.leave_lobby(l);
                    self.busy = false;
                    events.push(Event::Failed(if ours {
                        "That lobby runs a different version of typefever".into()
                    } else {
                        "That isn't a typefever lobby".into()
                    }));
                    return;
                }
                self.visibility = if mm.lobby_data(l, "vis").as_deref() == Some("public") {
                    Visibility::Public
                } else {
                    Visibility::Friends
                };
                self.entered(l, events);
            }
            Pending::Entered(Err(())) => {
                self.busy = false;
                events.push(Event::Failed("Couldn't join. The lobby may be full or gone".into()));
            }
            Pending::Join(l) => self.join(l.raw()),
            Pending::Persona(id) => self.avatar_changed.push(id),
            Pending::Ticket(Ok(hex)) => events.push(Event::Ticket(hex)),
            Pending::Ticket(Err(e)) => eprintln!("typefever: Steam gave no sign-in ticket: {e}"),
        }
    }

    fn entered(&mut self, l: LobbyId, events: &mut Vec<Event>) {
        let Some(s) = &self.steam else { return };
        // Now that the new lobby has us, leave the old one.
        if let Some(old) = self.lobby.filter(|old| *old != l) {
            s.client.matchmaking().leave_lobby(old);
        }
        self.lobby = Some(l);
        self.busy = false;
        self.members.clear();
        self.owner = s.client.matchmaking().lobby_owner(l).raw();
        // Friends can join from the Steam friends list.
        s.client.friends().set_rich_presence("connect", Some(&format!("+connect_lobby {}", l.raw())));
        let mut ignore = Vec::new();
        self.refresh(&mut ignore);
        events.push(Event::Entered);
    }

    /// Update members and host from Steam, reporting who came and went.
    fn refresh(&mut self, events: &mut Vec<Event>) {
        let (Some(s), Some(l)) = (&self.steam, self.lobby) else { return };
        let mm = s.client.matchmaking();
        let friends = s.client.friends();
        let all = mm.lobby_members(l);
        let me = s.me.raw();
        let now = Instant::now();
        for id in &all {
            self.seen.entry(id.raw()).or_insert(now);
        }
        self.seen.retain(|id, _| all.iter().any(|a| a.raw() == *id));
        self.listed = all.iter().map(|id| id.raw()).collect();
        *s.peers.lock().unwrap() = self.listed.iter().copied().filter(|&id| id != me).collect();
        // Listed but silent too long: their game is gone, whatever Steam says.
        let ids: Vec<SteamId> = all
            .into_iter()
            .filter(|id| id.raw() == me || self.seen.get(&id.raw()).is_some_and(|t| t.elapsed().as_secs_f64() < GONE_AFTER))
            .collect();
        let first = self.members.is_empty();
        let old: HashMap<u64, String> = self.members.iter().map(|m| (m.id, m.name.clone())).collect();
        let members: Vec<Member> = ids
            .iter()
            .map(|id| Member {
                id: id.raw(),
                name: friends.get_friend(*id).name(),
                level: mm.get_lobby_member_data(l, *id, "level").and_then(|v| v.parse().ok()),
                busy: mm.get_lobby_member_data(l, *id, "busy").as_deref() == Some("1"),
                vote: mm.get_lobby_member_data(l, *id, "vote").as_deref().and_then(crate::casual::parse_vote),
                last: mm.get_lobby_member_data(l, *id, "last").and_then(|v| v.parse().ok()),
                recent: mm.get_lobby_member_data(l, *id, "wpm").and_then(|v| v.parse().ok()),
            })
            .collect();
        if !first {
            for m in &members {
                if !old.contains_key(&m.id) {
                    events.push(Event::Joined(m.name.clone()));
                }
            }
            for (id, name) in &old {
                if !members.iter().any(|m| m.id == *id) {
                    events.push(Event::Left(*id, name.clone()));
                }
            }
        }
        self.members = members;
        // Steam's owner, unless their game went silent: then the remaining
        // player with the lowest id runs the lobby (everyone picks the same).
        let steam_owner = mm.lobby_owner(l).raw();
        let owner = if self.members.iter().any(|m| m.id == steam_owner) {
            steam_owner
        } else {
            self.members.iter().map(|m| m.id).min().unwrap_or(steam_owner)
        };
        if owner != self.owner && owner == s.me.raw() && !first {
            events.push(Event::NowHost);
        }
        self.owner = owner;
    }

    fn receive(&mut self, events: &mut Vec<Event>) {
        let Some(s) = &self.steam else { return };
        let got = std::mem::take(&mut *s.inbox.lock().unwrap());
        for (from, data, at) in got {
            let member = self.listed.contains(&from);
            if member {
                self.seen.insert(from, at);
            }
            let friend = !member && s.client.friends().get_friend(SteamId::from_raw(from)).has_friend(steamworks::FriendFlags::IMMEDIATE);
            if !member && !friend {
                eprintln!("typefever: dropped a message from {from} (not in the lobby, not a friend)");
                continue;
            }
            if let Ok(msg) = serde_json::from_slice::<Msg>(&data) {
                // Outside the lobby, friends may only swap profiles.
                if !member && !matches!(msg, Msg::ProfileRequest | Msg::Profile(_)) {
                    continue;
                }
                events.push(Event::Message(from, msg, at.elapsed().as_secs_f64()));
            }
        }
    }
}

impl Drop for Online {
    fn drop(&mut self) {
        self.leave();
        if let Some(s) = &self.steam {
            s.stop.store(true, Ordering::Relaxed);
        }
    }
}

/// "+connect_lobby 1234" from Steam's "Join game".
pub fn parse_connect(connect: &str) -> Option<LobbyId> {
    let mut parts = connect.split_whitespace();
    (parts.next()? == "+connect_lobby").then_some(())?;
    parts.next()?.parse().ok().map(LobbyId::from_raw)
}

const CODE_ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Lobby id as a short code, in Crockford base 32 (no I, L, O or U).
pub fn encode_code(mut id: u64) -> String {
    let mut out = Vec::new();
    while id > 0 {
        out.push(CODE_ALPHABET[(id % 32) as usize]);
        id /= 32;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// Reads a code, forgiving case, spaces, dashes and look-alike letters.
pub fn decode_code(code: &str) -> Option<u64> {
    let mut id: u64 = 0;
    let mut any = false;
    for c in code.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let v = CODE_ALPHABET.iter().position(|&a| a as char == c)? as u64;
        id = id.checked_mul(32)?.checked_add(v)?;
        any = true;
    }
    any.then_some(id)
}
