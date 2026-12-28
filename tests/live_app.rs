//! The game itself, drawn offscreen, opening against a real server in
//! development. Same rules as `live_server.rs`: a throwaway database, your own
//! Steam id, and run only when asked for. Steam isn't used. Point
//! `XDG_DATA_HOME` at a scratch folder.
//!
//!     TYPEFEVER_TEST_API=http://localhost:8081 TYPEFEVER_TEST_STEAM_ID=... XDG_DATA_HOME=... cargo test --test live_app -- --ignored
//!
//! Pictures go to `target/screens/live-*.png`.

use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use eframe::egui::{Event, Key, Modifiers, Vec2};
use egui_kittest::Harness;
use typefever::app::TypeFever;
use typefever::backend::asks::{Answer, Ask};
use typefever::backend::client::{Client, Step};
use typefever::backend::http::{Http, is_local};
use typefever::backend::types::{RaceKind, RaceUpload};
use typefever::daily::now;
use typefever::replay::demo;

fn open() -> Harness<'static, TypeFever> {
    Harness::builder()
        .with_size(Vec2::new(1900.0, 1150.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .build_eframe(|cc| TypeFever::new(cc))
}

/// Real time passes too: the server works on its own clock.
fn run(h: &mut Harness<TypeFever>, seconds: f32) {
    for _ in 0..(seconds * 60.0) as u32 {
        h.step();
        std::thread::sleep(Duration::from_millis(8));
    }
}

fn press(h: &mut Harness<TypeFever>, key: Key) {
    for pressed in [true, false] {
        h.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
        h.step();
    }
}

/// Passes connections to `from` on to `to`.
fn forward(from: &str, to: String) {
    let listener = TcpListener::bind(from).unwrap();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let Ok(server) = TcpStream::connect(&to) else { continue };
            for (mut a, mut b) in [(client.try_clone().unwrap(), server.try_clone().unwrap()), (server, client)] {
                std::thread::spawn(move || std::io::copy(&mut a, &mut b));
            }
        }
    });
}

fn picture(h: &mut Harness<TypeFever>, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/screens");
    std::fs::create_dir_all(&dir).unwrap();
    h.render().unwrap().save(dir.join(format!("live-{name}.png"))).unwrap();
}

#[test]
#[ignore]
fn the_game_opens_on_your_races() {
    let url = std::env::var("TYPEFEVER_TEST_API").expect("set TYPEFEVER_TEST_API");
    let id = std::env::var("TYPEFEVER_TEST_STEAM_ID").expect("set TYPEFEVER_TEST_STEAM_ID");
    assert!(is_local(&url), "only a server on this computer");
    let mut c = Client::new(Http::new(&url), id.parse().unwrap());
    let mut ask = |ask: Ask, race: Option<RaceUpload>| {
        match race {
            Some(r) => c.add(r),
            None => c.ask(ask, now()),
        }
        loop {
            match c.step(now()) {
                Step::NeedTicket => c.set_ticket(id.clone()),
                other => return other,
            }
        }
    };
    let Step::Answered(_, Ok(Answer::Races(before))) = ask(Ask::Races, None) else { panic!("no answer") };
    assert!(before.is_empty(), "this player has races here: use a throwaway database");
    for (i, text) in typefever::passages::load().iter().take(3).enumerate() {
        let race = RaceUpload::new(RaceKind::Solo, None, &demo(text, "Me", 80.0 + 10.0 * i as f64)).unwrap();
        assert!(matches!(ask(Ask::Races, Some(race)), Step::Uploaded(r) if !r.flagged));
    }

    // SAFETY: the only test here, before the game starts any thread.
    unsafe {
        std::env::set_var("TYPEFEVER_MUTE", "1");
        std::env::set_var("TYPEFEVER_API_URL", &url);
    }
    let mut h = open();
    run(&mut h, 0.3);
    picture(&mut h, "connecting");
    run(&mut h, 3.0);
    picture(&mut h, "home");
    press(&mut h, Key::S);
    run(&mut h, 1.0);
    press(&mut h, Key::J);
    press(&mut h, Key::Enter);
    run(&mut h, 2.0);
    picture(&mut h, "details");
    drop(h);

    // Nothing listens there yet.
    // SAFETY: that game's threads are done or only waiting to end.
    unsafe {
        std::env::set_var("TYPEFEVER_API_URL", "http://localhost:8099");
    }
    let mut h = open();
    run(&mut h, 2.0);
    picture(&mut h, "failed");
    press(&mut h, Key::Enter);
    run(&mut h, 1.0);
    picture(&mut h, "offline");

    // The server comes back: it connects by itself, within its first wait.
    forward("127.0.0.1:8099", url.trim_start_matches("http://").to_string());
    run(&mut h, 5.0);
    picture(&mut h, "back");
    drop(h);

    assert_eq!(ask(Ask::DeleteAccount, None), Step::Answered(Ask::DeleteAccount, Ok(Answer::Done)));
}
