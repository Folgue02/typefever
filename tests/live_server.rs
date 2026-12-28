//! The game's real client against a real server in development. The player is
//! deleted at the end, so use a server with a throwaway database (`bootTestRun`
//! in typefever-api). It stops if the player already has races there. Ignored by
//! default; run it with your own Steam id (the server looks it up on Steam):
//!
//!     TYPEFEVER_TEST_API=http://localhost:8080 TYPEFEVER_TEST_STEAM_ID=... cargo test --test live_server -- --ignored
//!
//! Only an address on this computer is taken.

use typefever::backend::asks::{Answer, Ask, NoAnswer};
use typefever::backend::client::{Client, Step};
use typefever::backend::http::{Http, is_local};
use typefever::backend::types::{RaceKind, RaceUpload, random_uuid};
use typefever::daily::now;
use typefever::race::Race;
use typefever::replay::{Replay, demo};

fn player() -> u64 {
    std::env::var("TYPEFEVER_TEST_STEAM_ID").ok().and_then(|s| s.parse().ok()).expect("set TYPEFEVER_TEST_STEAM_ID")
}

/// Asks and waits for the answer, signing in when needed.
fn ask(c: &mut Client<Http>, ask: Ask) -> Result<Answer, NoAnswer> {
    c.ask(ask.clone(), now());
    for _ in 0..4 {
        match c.step(now()) {
            Step::NeedTicket => c.set_ticket(player().to_string()),
            Step::Answered(a, answer) if a == ask => return answer,
            other => panic!("{ask:?}: {other:?}"),
        }
    }
    panic!("{ask:?}: no answer");
}

#[test]
#[ignore]
fn a_players_whole_life() {
    let url = std::env::var("TYPEFEVER_TEST_API").expect("set TYPEFEVER_TEST_API");
    assert!(is_local(&url), "only a server on this computer");
    let mut c = Client::new(Http::new(&url), player());

    // Never delete someone's real races.
    let Ok(Answer::Export(json)) = ask(&mut c, Ask::Export) else { panic!("no export") };
    let before: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(before["races"].as_array().map(Vec::len), Some(0), "this player has races here: use a throwaway database");

    let Ok(Answer::Me(me)) = ask(&mut c, Ask::Me) else { panic!("no account") };
    assert!(me.show_on_leaderboards);
    let Ok(Answer::Daily(daily)) = ask(&mut c, Ask::Daily) else { panic!("no daily challenge") };

    let mut replay = demo(&daily.text, "Test", 80.0);
    replay.mode = daily.mode.clone();
    replay.timestamp = now();
    let race = RaceUpload::new(RaceKind::Daily, None, &replay).unwrap();
    c.add(race);
    let Step::Uploaded(receipt) = c.step(now()) else { panic!("not uploaded") };
    println!("receipt: {receipt:?}");
    assert!(!receipt.flagged);

    let Ok(Answer::Board(board)) = ask(&mut c, Ask::DailyBoard) else { panic!("no board") };
    assert!(board.you.is_some());
    let Ok(Answer::Replay(theirs)) = ask(&mut c, Ask::Replay { race_id: receipt.race_id }) else { panic!("no replay") };
    let theirs = theirs.into_replay().unwrap();
    assert_eq!((theirs.text, theirs.inputs), (daily.text.clone(), replay.inputs.clone()));

    // A custom match round its clock ended, with a place told later.
    let mut run = Race::new(&daily.text);
    for &i in &replay.inputs[..60] {
        run.apply(i);
    }
    let end = replay.inputs[59].t() + 0.5;
    run.cut(end);
    let r = run.result().unwrap();
    let round = Replay { mode: "classic".into(), time_limit: None, wpm: r.wpm, accuracy: r.accuracy, seconds: r.seconds, inputs: r.inputs, ..replay.clone() };
    let round = RaceUpload { cut: true, ..RaceUpload::new(RaceKind::Match, None, &round).unwrap() };
    c.add(round.clone());
    let Step::Uploaded(cut) = c.step(now()) else { panic!("cut race not uploaded") };
    println!("cut race: {cut:?}");
    assert!(!cut.flagged && !cut.personal_best);
    assert_eq!(ask(&mut c, Ask::Place { race: round.client_race_id.clone(), place: 2, racers: 5 }), Ok(Answer::Done));
    assert!(matches!(ask(&mut c, Ask::Place { race: random_uuid(), place: 1, racers: 2 }), Err(NoAnswer::Refused(code)) if code == "RACE_NOT_FOUND"));
    let mut ghost = replay.clone();
    ghost.mode = "classic".into();
    ghost.time_limit = None;
    c.add(RaceUpload::new(RaceKind::Ghost, None, &ghost).unwrap());
    let Step::Uploaded(against) = c.step(now()) else { panic!("ghost race not uploaded") };
    assert!(!against.flagged);

    // All of them come back as the game would have kept them.
    let Ok(Answer::Races(races)) = ask(&mut c, Ask::Races) else { panic!("no races") };
    println!("races: {races:?}");
    let races: Vec<_> = races.into_iter().map(|r| r.into_record()).collect();
    assert_eq!(races.iter().map(|r| r.mode.as_str()).collect::<Vec<_>>(), [daily.mode.as_str(), "match", "ghost"]);
    assert_eq!((races[1].id.as_str(), races[1].place), (round.client_race_id.as_str(), Some((2, 5))));
    assert_eq!(races[1].keys, run.key_counts(), "cut short");
    let mut whole = replay.new_race();
    for &i in &replay.inputs {
        whole.apply(i);
    }
    assert_eq!(races[0].keys, whole.key_counts());
    assert!((races[1].wpm - r.wpm).abs() < 0.5 && (races[1].seconds - r.seconds).abs() < 0.1);
    let Ok(Answer::Replay(back)) = ask(&mut c, Ask::Replay { race_id: cut.race_id }) else { panic!("no replay of the cut race") };
    assert_eq!(back.inputs.len(), 60);

    assert_eq!(ask(&mut c, Ask::ShowOnBoards(false)), Ok(Answer::Done));
    let Ok(Answer::Board(board)) = ask(&mut c, Ask::DailyBoard) else { panic!("no board") };
    assert!(board.you.is_none(), "hidden");
    assert!(matches!(ask(&mut c, Ask::Me), Ok(Answer::Me(m)) if !m.show_on_leaderboards));

    let Ok(Answer::Export(json)) = ask(&mut c, Ask::Export) else { panic!("no export") };
    assert!(json.contains(&player().to_string()));

    assert_eq!(ask(&mut c, Ask::DeleteAccount), Ok(Answer::Done));
    assert_eq!(c.step(now()), Step::Idle);
    // Signing in again starts over, as someone nobody hid.
    assert!(matches!(ask(&mut c, Ask::Me), Ok(Answer::Me(m)) if m.show_on_leaderboards));
    assert_eq!(ask(&mut c, Ask::DeleteAccount), Ok(Answer::Done));
}
