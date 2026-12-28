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
use typefever::backend::queue::{self, Queue, Queued};
use typefever::backend::types::{RaceKind, RaceUpload};
use typefever::daily::now;
use typefever::replay::demo;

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
    let dir = std::env::temp_dir().join(format!("typefever-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut c = Client::new(Http::new(&url), Queue::load(dir.clone()), player());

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
    let item = Queued { steam_id: player(), race };
    queue::write(&dir, &item).unwrap();
    c.add(item, now());
    let Step::Uploaded(receipt) = c.step(now()) else { panic!("not uploaded") };
    println!("receipt: {receipt:?}");
    assert!(!receipt.flagged);
    assert!(Queue::load(dir.clone()).is_empty());

    let Ok(Answer::Board(board)) = ask(&mut c, Ask::DailyBoard) else { panic!("no board") };
    assert!(board.you.is_some());
    let Ok(Answer::Replay(theirs)) = ask(&mut c, Ask::Replay { race_id: receipt.race_id }) else { panic!("no replay") };
    let theirs = theirs.into_replay().unwrap();
    assert_eq!((theirs.text, theirs.inputs), (daily.text, replay.inputs));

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
    let _ = std::fs::remove_dir_all(&dir);
}
