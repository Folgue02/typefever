use typefever::online::*;

#[test]
fn codes_round_trip() {
    for id in [1u64, 109775241046190781, u64::MAX] {
        let code = encode_code(id);
        assert_eq!(decode_code(&code), Some(id));
        assert_eq!(decode_code(&code.to_lowercase()), Some(id));
    }
    assert_eq!(decode_code("3B-ZQ"), decode_code("3bzq"));
    assert_eq!(decode_code("hello!"), None);
    assert_eq!(decode_code(""), None);
}

#[test]
fn connect_strings() {
    assert_eq!(parse_connect("+connect_lobby 42").map(|l| l.raw()), Some(42));
    assert!(parse_connect("+other 42").is_none());
}

/// Needs Steam running: `cargo test -- --ignored steam_lobby`.
#[test]
#[ignore]
fn steam_lobby() {
    let mut online = Online::start();
    assert!(online.unavailable().is_none(), "Steam isn't running");
    online.create(Visibility::Friends, "classic");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut entered = false;
    while !entered && std::time::Instant::now() < deadline {
        entered = online.poll().iter().any(|e| matches!(e, Event::Entered));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(entered, "no lobby within 15 s");
    eprintln!("overlay in game: {}, friends: {}", online.overlay(), online.friends().len());
    assert!(online.is_host());
    assert_eq!(online.members().len(), 1);
    assert_eq!(online.lobby_mode().as_deref(), Some("classic"));
    let code = online.code().unwrap();
    assert!(decode_code(&code).is_some());
    online.leave();
    assert!(!online.in_lobby());
}

#[test]
fn messages_round_trip() {
    let m = Msg::Progress { race: 7, typed: 120, wpm: 88.5, done: Some(Finish { wpm: 90.0, accuracy: 0.97, seconds: 41.0, ..Default::default() }) };
    let back: Msg = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    assert!(matches!(back, Msg::Progress { race: 7, typed: 120, .. }));
}
