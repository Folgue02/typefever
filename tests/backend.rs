//! Uploading races, against a made-up server.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use typefever::backend::asks::{Answer, Ask, NoAnswer, RemoteReplay};
use typefever::backend::client::{Call, Client, Method, Reply, Step, Transport};
use typefever::backend::http::is_local;
use typefever::backend::types::{RaceKind, RaceUpload, random_uuid, version_less};
use typefever::modes::GameMode;
use typefever::race::Race;
use typefever::replay::demo;

const ME: u64 = 76_561_198_000_000_001;

/// What was asked: path, token, body.
type Calls = Rc<RefCell<Vec<(String, Option<String>, String)>>>;

struct Server {
    calls: Calls,
    answers: RefCell<VecDeque<Result<(u16, String), String>>>,
}

impl Transport for Server {
    fn send(&self, call: &Call, token: Option<&str>) -> Result<Reply, String> {
        let what = match (call.method, call.body) {
            (Method::Get, _) => "GET".to_string(),
            (Method::Delete, _) => "DELETE".to_string(),
            (_, body) => body.unwrap_or_default().to_string(),
        };
        self.calls.borrow_mut().push((call.path.into(), token.map(String::from), what));
        self.answers.borrow_mut().pop_front().expect("no more calls expected").map(|(status, body)| Reply { status, body })
    }
}

fn race(timestamp: u64) -> RaceUpload {
    let mut replay = demo("The quick brown fox jumps over the lazy dog, twice.", "Me", 90.0);
    replay.timestamp = timestamp;
    RaceUpload::new(RaceKind::Solo, None, &replay).unwrap()
}

/// A client with `races` races to send, and a server that gives `answers`.
fn setup(races: u64, answers: Vec<Result<(u16, String), String>>) -> (Client<Server>, Calls) {
    let calls = Calls::default();
    let server = Server { calls: calls.clone(), answers: RefCell::new(answers.into()) };
    let mut client = Client::new(server, ME);
    for i in 0..races {
        client.add(race(i));
    }
    (client, calls)
}

fn not_sent(step: Step) -> bool {
    matches!(step, Step::NotSent { why: NoAnswer::Offline, client_race_id } if !client_race_id.is_empty())
}

fn signed_in(token: &str) -> Result<(u16, String), String> {
    Ok((200, format!(r#"{{"accessToken":"{token}","expiresAt":"1766800000","tokenType":"Bearer","player":{{"steamId":"{ME}","displayName":"Me","avatarUrl":null}},"minGameVersion":"0.0.1"}}"#)))
}

fn stored() -> Result<(u16, String), String> {
    Ok((201, r#"{"raceId":"7","flagged":false,"personalBest":true,"kind":"solo"}"#.into()))
}

fn status(code: u16) -> Result<(u16, String), String> {
    Ok((code, r#"{"code":"SOMETHING","detail":"Why"}"#.into()))
}

#[test]
fn signs_in_once_then_uploads_oldest_first() {
    let (mut c, calls) = setup(2, vec![signed_in("abc"), stored(), stored()]);
    assert_eq!(c.step(100), Step::NeedTicket);
    c.set_ticket("beef".into());
    assert!(matches!(c.step(100), Step::Uploaded(r) if r.personal_best && r.kind == Some(RaceKind::Solo) && r.race_id == "7" && !r.client_race_id.is_empty()));
    assert!(matches!(c.step(100), Step::Uploaded(_)));
    assert_eq!(c.step(100), Step::Idle);

    let calls = calls.borrow();
    assert_eq!(calls.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["/v1/auth/steam", "/v1/races", "/v1/races"]);
    assert!(calls[0].1.is_none() && calls[0].2.contains(r#""ticket":"beef""#));
    assert_eq!(calls[1].1.as_deref(), Some("abc"));
    assert!(calls[1].2.contains(r#""timestamp":0"#));
}

#[test]
fn an_expired_token_signs_in_again_and_resends_the_same_race() {
    let (mut c, calls) = setup(2, vec![signed_in("a"), stored(), status(401), signed_in("b"), stored()]);
    c.set_ticket("1".into());
    assert!(matches!(c.step(0), Step::Uploaded(_)));
    assert_eq!(c.step(0), Step::NeedTicket);
    c.set_ticket("2".into());
    assert!(matches!(c.step(0), Step::Uploaded(_)));
    let calls = calls.borrow();
    assert_eq!(calls[2].2, calls[4].2, "same body, same clientRaceId");
    assert_eq!(calls[4].1.as_deref(), Some("b"));
}

#[test]
fn a_question_always_gets_an_answer() {
    let ghost = Ask::Ghost { mode: GameMode::Classic, near: 104.0 };
    let missing = Ok((404, r#"{"code":"GHOST_NOT_FOUND"}"#.to_string()));
    let (mut c, calls) = setup(0, vec![signed_in("a"), missing, Err("down".into()), signed_in("b"), status(401)]);
    c.ask(ghost.clone(), 0);
    assert_eq!(c.step(0), Step::NeedTicket);
    c.set_ticket("1".into());
    assert_eq!(c.step(0), Step::Answered(ghost, Err(NoAnswer::Refused("GHOST_NOT_FOUND".into()))));
    assert_eq!(calls.borrow()[1].0, "/v1/ghosts?mode=classic&near=104.0");
    c.ask(Ask::Rating, 0);
    assert_eq!(c.step(0), Step::Answered(Ask::Rating, Err(NoAnswer::Offline)));
    // An id from another player can't lead anywhere else.
    let bad = Ask::Match { match_id: "../../x?y".into() };
    c.ask(bad.clone(), 0);
    assert!(matches!(c.step(0), Step::Answered(a, Err(NoAnswer::Refused(_))) if a == bad));
    // Steam never gave a ticket.
    let (mut c, _) = setup(0, vec![]);
    c.ask(Ask::Rating, 0);
    assert_eq!(c.step(0), Step::NeedTicket);
    assert_eq!(c.step(20), Step::Answered(Ask::Rating, Err(NoAnswer::Offline)));
    assert_eq!(c.step(20), Step::Idle);
}

#[test]
fn an_expired_token_asks_again_once_signed_in() {
    let rating = || Ok((200, r#"{"rating":1512.5,"rd":80.0,"tier":"gold","placementLeft":0,"wins":3,"races":9}"#.to_string()));
    let (mut c, _) = setup(0, vec![signed_in("a"), rating(), status(401), signed_in("b"), rating()]);
    c.set_ticket("1".into());
    c.ask(Ask::Rating, 0);
    assert!(matches!(c.step(0), Step::Answered(_, Ok(_))));
    c.ask(Ask::Rating, 5);
    assert_eq!(c.step(5), Step::NeedTicket);
    c.set_ticket("2".into());
    assert!(matches!(c.step(6), Step::Answered(_, Ok(Answer::Rating(r))) if r.wins == 3));
}

#[test]
fn boards_and_matches_read_as_the_contract_says() {
    let entry = r#"{"place":1,"steamId":"9","displayName":"Ana","avatarUrl":null,"wpm":120.5,"accuracy":0.98,"raceId":"4"}"#;
    let board = Ok((200, format!(r#"{{"entries":[{entry}]}}"#)));
    let open = r#"{"matchId":"m","mode":"classic","settled":false,"entries":[{"place":null,"steamId":"9","displayName":"Ana","wpm":null,"rating":null}]}"#;
    let ranked = r#"{"entries":[{"place":1,"steamId":"9","displayName":"Ana","avatarUrl":"x","rating":1950,"tier":"mythic"}],"you":{"place":7,"rating":1400}}"#;
    let joined = r#"{"matchId":"m","mode":"sprint60","text":"Go.","timeLimit":60}"#;
    let (mut c, calls) = setup(0, vec![signed_in("a"), board, Ok((200, open.into())), Ok((200, ranked.into())), Ok((200, joined.into()))]);
    c.set_ticket("1".into());
    c.ask(Ask::FriendsBoard { mode: GameMode::Words, steam_ids: vec![9, 10] }, 0);
    c.ask(Ask::Match { match_id: random_uuid() }, 0);
    c.ask(Ask::RankedBoard, 0);
    c.ask(Ask::JoinMatch { match_id: random_uuid(), mode: GameMode::Sprint60 }, 0);
    assert!(matches!(c.step(0), Step::Answered(_, Ok(Answer::Board(b))) if b.you.is_none() && b.entries[0].display_name == "Ana"));
    assert!(matches!(c.step(0), Step::Answered(_, Ok(Answer::Match(m))) if !m.settled && m.entries[0].place.is_none()));
    assert!(matches!(c.step(0), Step::Answered(_, Ok(Answer::RankedBoard(b))) if b.you.as_ref().is_some_and(|y| y.place == 7)));
    assert!(matches!(c.step(0), Step::Answered(_, Ok(Answer::JoinedMatch(j))) if j.time_limit == Some(60.0)));
    assert_eq!(calls.borrow()[1].2, r#"{"steamIds":["9","10"]}"#);
}

#[test]
fn someone_elses_race_becomes_a_replay() {
    let json = r#"{"raceId":"4","steamId":"9","displayName":"Ana","version":1,"timestamp":5,"mode":"sprint30","text":"ab","timeLimit":30,"wpm":1.0,"accuracy":1.0,"seconds":30.0,"inputs":[[0,"a"],[9,"\b"]]}"#;
    let remote: RemoteReplay = serde_json::from_str(json).unwrap();
    let replay = remote.clone().into_replay().unwrap();
    assert_eq!((replay.name.as_str(), replay.time_limit, replay.inputs.len()), ("Ana", Some(30.0), 2));
    assert!(RemoteReplay { version: 99, ..remote }.into_replay().is_none());
}

#[test]
fn only_counting_modes_upload() {
    let mut replay = demo("Some text to type here.", "Me", 90.0);
    for (mode, counts) in [("classic", true), ("words", true), ("sprint30", true), ("sprint60", true), ("custom", false), ("practice", false), ("lessons", false)] {
        replay.mode = mode.into();
        assert_eq!(RaceUpload::new(RaceKind::Solo, None, &replay).is_some(), counts, "{mode}");
    }
}

#[test]
fn a_race_is_sent_in_the_agreed_shape() {
    let v = serde_json::to_value(race(3)).unwrap();
    for key in ["clientRaceId", "gameVersion", "kind", "version", "timestamp", "mode", "text", "timeLimit", "wpm", "accuracy", "seconds", "inputs"] {
        assert!(v.get(key).is_some(), "{key}");
    }
    assert_eq!(v["kind"], "solo");
    assert_eq!(v["inputs"][0], serde_json::json!([0, "T"]));
    assert!(v.get("matchId").is_none() && v.get("name").is_none() && v.get("cut").is_none());
    let cut = RaceUpload { cut: true, kind: RaceKind::Match, ..race(3) };
    let v = serde_json::to_value(cut).unwrap();
    assert_eq!((&v["cut"], &v["kind"]), (&serde_json::json!(true), &serde_json::json!("match")));
}

#[test]
fn a_race_knows_it_was_cut() {
    let mut r = Race::new("ab");
    r.type_char('a', 0.0);
    r.cut(1.0);
    assert!(r.was_cut());
    let mut done = Race::new("ab");
    done.type_char('a', 0.0);
    done.type_char('b', 1.0);
    done.cut(2.0);
    assert!(!done.was_cut());
}

#[test]
fn small_helpers() {
    let id = random_uuid();
    assert_eq!(id.len(), 36);
    assert_eq!(id.as_bytes()[14], b'4');
    assert!(matches!(id.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    assert_ne!(id, random_uuid());
    assert!(version_less("1.9.2", "1.10.0") && !version_less("1.0.0", "1.0.0"));
    assert!(is_local("http://localhost:8080") && is_local("http://127.0.0.1/x"));
    for url in ["https://localhost", "http://example.com", "http://localhost.example.com", "http://localhost:1@example.com"] {
        assert!(!is_local(url), "{url}");
    }
}

fn done() -> Result<(u16, String), String> {
    Ok((204, String::new()))
}

#[test]
fn account_requests_follow_the_contract() {
    let me = Ok((200, r#"{"steamId":"9","displayName":"Ana","modes":[],"showOnLeaderboards":false}"#.to_string()));
    let export = Ok((200, r#"{"races":[]}"#.to_string()));
    let (mut c, calls) = setup(0, vec![signed_in("a"), me, done(), export]);
    c.set_ticket("1".into());
    c.ask(Ask::Me, 0);
    c.ask(Ask::ShowOnBoards(true), 0);
    c.ask(Ask::Export, 0);
    assert!(matches!(c.step(0), Step::Answered(_, Ok(Answer::Me(m))) if !m.show_on_leaderboards));
    assert_eq!(c.step(0), Step::Answered(Ask::ShowOnBoards(true), Ok(Answer::Done)));
    assert!(matches!(c.step(0), Step::Answered(_, Ok(Answer::Export(json))) if json == r#"{"races":[]}"#));
    let calls = calls.borrow();
    assert_eq!((calls[2].0.as_str(), calls[2].2.as_str()), ("/v1/players/me", r#"{"showOnLeaderboards":true}"#));
    assert_eq!(calls[3].0, "/v1/players/me/export");
}

#[test]
fn races_and_places_follow_the_contract() {
    let list = r#"{"races":[{"raceId":7,"clientRaceId":"a","kind":"solo","mode":"classic","finishedAt":5,"passage":1,"wpm":90,"accuracy":1,"seconds":20,"cut":false,"place":null,"racers":null,"keys":{}}]}"#;
    let (mut c, calls) = setup(0, vec![signed_in("a"), Ok((200, list.into())), done()]);
    c.set_ticket("1".into());
    c.ask(Ask::Races, 0);
    assert!(matches!(c.step(0), Step::Answered(Ask::Races, Ok(Answer::Races(r))) if r.len() == 1 && r[0].race_id == "7"));
    let place = Ask::Place { race: "a-1".into(), place: 2, racers: 5 };
    c.ask(place.clone(), 0);
    assert_eq!(c.step(0), Step::Answered(place, Ok(Answer::Done)));
    let calls = calls.borrow();
    assert_eq!((calls[1].0.as_str(), calls[2].0.as_str()), ("/v1/players/me/races", "/v1/races/a-1/place"));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&calls[2].2).unwrap(), serde_json::json!({ "place": 2, "racers": 5 }));
}

#[test]
fn a_short_drop_doesnt_lose_the_race() {
    let (mut c, calls) = setup(1, vec![signed_in("a"), Err("no route".into()), status(503), stored()]);
    c.set_ticket("1".into());
    assert_eq!(c.step(100), Step::Wait(2));
    assert_eq!(c.step(101), Step::Wait(1), "not before its time");
    assert_eq!(c.step(102), Step::Wait(4));
    assert!(matches!(c.step(106), Step::Uploaded(_)));
    assert_eq!(c.step(106), Step::Idle);
    let calls = calls.borrow();
    assert!(calls[1].2 == calls[2].2 && calls[2].2 == calls[3].2, "the same clientRaceId each time");
}

#[test]
fn a_race_that_cant_reach_the_server_is_given_up() {
    let odd = |code| Ok((code, "<html>".to_string()));
    // No route, trouble there, or answers that aren't our server's.
    let (mut c, calls) = setup(3, vec![signed_in("a"), Err("no route".into()), status(500), status(408), status(429), odd(404), odd(200), stored()]);
    c.set_ticket("1".into());
    for start in [0, 100] {
        assert_eq!(c.step(start), Step::Wait(2));
        assert_eq!(c.step(start + 2), Step::Wait(4));
        assert!(not_sent(c.step(start + 6)));
    }
    assert!(matches!(c.step(106), Step::Uploaded(_)), "back up: the next race goes at once");
    assert_eq!(c.step(9999), Step::Idle);
    assert_eq!(calls.borrow().len(), 8, "three tries each");
}

#[test]
fn a_question_doesnt_wait_for_a_retry() {
    let daily = Ok((200, r#"{"day":"2026-12-28","mode":"classic","text":"Hi."}"#.to_string()));
    let (mut c, _) = setup(1, vec![signed_in("a"), status(503), daily, stored()]);
    c.set_ticket("1".into());
    assert_eq!(c.step(100), Step::Wait(2));
    c.ask(Ask::Daily, 100);
    assert!(matches!(c.step(100), Step::Answered(Ask::Daily, Ok(_))));
    // The clock was set back: still only a moment.
    assert_eq!(c.step(10), Step::Wait(4));
    assert!(matches!(c.step(14), Step::Uploaded(_)));
}

#[test]
fn a_race_is_not_sent_without_signing_in() {
    let down = || Err("no route".to_string());
    // The server is down. Each try needs a new ticket.
    let (mut c, _) = setup(1, vec![down(), down(), down()]);
    for (now, wait) in [(0, 2), (2, 4)] {
        c.set_ticket("1".into());
        assert_eq!(c.step(now), Step::Wait(wait));
    }
    assert_eq!(c.step(6), Step::NeedTicket);
    c.set_ticket("1".into());
    assert!(not_sent(c.step(6)));
    assert_eq!(c.step(6), Step::Idle);
    // A new token is refused: no loop.
    let (mut c, _) = setup(1, vec![signed_in("a"), status(401)]);
    c.set_ticket("1".into());
    assert!(not_sent(c.step(0)));
    assert_eq!(c.step(0), Step::Idle);
    // Steam never gives a ticket; a later race gets its own chance.
    let (mut c, _) = setup(2, vec![signed_in("a"), stored()]);
    assert_eq!(c.step(100), Step::NeedTicket);
    assert_eq!(c.step(115), Step::NeedTicket);
    assert!(not_sent(c.step(120)));
    assert!(not_sent(c.step(120)));
    c.add(race(9));
    assert_eq!(c.step(500), Step::NeedTicket);
    c.set_ticket("1".into());
    assert!(matches!(c.step(501), Step::Uploaded(_)));
}

#[test]
fn a_refusal_from_our_server_is_told_apart() {
    let too_big = Ok((413, String::new()));
    let (mut c, _) = setup(3, vec![signed_in("a"), status(422), status(409), too_big]);
    c.set_ticket("1".into());
    assert!(matches!(c.step(0), Step::Rejected { why, client_race_id } if why == "422 SOMETHING Why" && !client_race_id.is_empty()));
    for _ in 0..2 {
        assert!(matches!(c.step(0), Step::Rejected { .. }));
    }
    assert_eq!(c.step(0), Step::Idle);
}

#[test]
fn an_old_game_sends_no_races() {
    let answer = signed_in("a").map(|(s, b)| (s, b.replace("0.0.1", "99.0.0")));
    let (mut c, calls) = setup(2, vec![answer]);
    c.set_ticket("1".into());
    for _ in 0..2 {
        assert!(matches!(c.step(0), Step::NotSent { why: NoAnswer::Outdated, .. }));
    }
    assert_eq!(c.step(0), Step::Idle);
    assert_eq!(calls.borrow().len(), 1);
}

#[test]
fn questions_go_before_races() {
    let daily = Ok((200, r#"{"day":"2026-12-28","mode":"classic","text":"Hi."}"#.to_string()));
    let (mut c, calls) = setup(1, vec![signed_in("a"), daily, stored()]);
    c.set_ticket("1".into());
    c.ask(Ask::Daily, 0);
    assert!(matches!(c.step(1), Step::Answered(Ask::Daily, Ok(Answer::Daily(d))) if d.text == "Hi."));
    assert!(matches!(c.step(1), Step::Uploaded(_)));
    assert_eq!(calls.borrow()[1], ("/v1/daily".to_string(), Some("a".to_string()), "GET".to_string()));
}

#[test]
fn deleting_the_account_leaves_nothing_that_would_make_a_new_one() {
    let (mut c, calls) = setup(2, vec![signed_in("a"), done()]);
    c.set_ticket("1".into());
    c.ask(Ask::DeleteAccount, 0);
    c.ask(Ask::Me, 0);
    assert_eq!(c.step(0), Step::Answered(Ask::DeleteAccount, Ok(Answer::Done)));
    assert_eq!(c.step(0), Step::Idle, "nothing left to send");
    assert_eq!(calls.borrow()[1].2, "DELETE");
}

#[test]
fn a_failed_delete_is_not_taken_for_done() {
    let page = Ok((200, "<html>Sign in to the hotel".to_string()));
    let (mut c, _) = setup(1, vec![signed_in("a"), page, status(500), stored()]);
    c.set_ticket("1".into());
    for _ in 0..2 {
        c.ask(Ask::DeleteAccount, 0);
        assert_eq!(c.step(0), Step::Answered(Ask::DeleteAccount, Err(NoAnswer::Offline)));
    }
    assert!(matches!(c.step(0), Step::Uploaded(_)), "the race still goes");
}
