use typefever::casual::*;

#[test]
fn ballots_offer_three_different_modes() {
    for seed in 0..50 {
        let b = Ballot::new(1, seed);
        assert_eq!(b.options.len(), CHOICES);
        let mut o = b.options.clone();
        o.dedup();
        assert_eq!(o.len(), CHOICES);
        assert!(b.options.iter().all(|m| POOL.contains(&m.as_str())));
    }
    let seen: std::collections::HashSet<Vec<String>> = (0..50).map(|s| Ballot::new(1, s).options).collect();
    assert!(seen.len() > 1, "ballots should vary");
}

#[test]
fn most_votes_win_and_stale_votes_dont_count() {
    let b = Ballot { id: 7, options: vec!["classic".into(), "words".into(), "sprint30".into()] };
    let votes = vec![
        (7, "words".to_string()),
        (7, "words".to_string()),
        (7, "classic".to_string()),
        (6, "classic".to_string()),
        (6, "classic".to_string()),
        (7, "sprint60".to_string()),
    ];
    assert_eq!(b.counts(&votes), vec![1, 2, 0]);
    for seed in 0..20 {
        assert_eq!(b.winner(&votes, seed), "words");
    }
}

#[test]
fn ties_and_empty_votes_pick_among_the_tied() {
    let b = Ballot { id: 1, options: vec!["classic".into(), "words".into(), "sprint30".into()] };
    let votes = vec![(1, "classic".to_string()), (1, "sprint30".to_string())];
    let picks: std::collections::HashSet<String> = (0..40).map(|s| b.winner(&votes, s)).collect();
    assert!(picks.contains("classic") && picks.contains("sprint30") && !picks.contains("words"));
    let any: std::collections::HashSet<String> = (0..40).map(|s| b.winner(&[], s)).collect();
    assert_eq!(any.len(), 3);
}

#[test]
fn rounds_end_thirty_seconds_after_the_first_finish() {
    assert_eq!(round_end(100.0, Some(40.0)), 170.0);
    assert_eq!(round_end(100.0, None), 400.0);
    assert_eq!(round_end(100.0, Some(290.0)), 400.0);
}

#[test]
fn values_round_trip() {
    assert_eq!(parse_phase(&phase(2, "classic")), Some((2, "classic".to_string())));
    assert_eq!(parse_phase("open"), None);
    assert_eq!(parse_vote(&vote_value(42, "words")), Some((42, "words".to_string())));
    assert_eq!(parse_vote("junk"), None);
}

#[test]
fn chat_is_cleaned() {
    assert_eq!(clean_chat("  gg\n "), Some("gg".into()));
    assert_eq!(clean_chat("\u{7}\t "), None);
    assert_eq!(clean_chat(&"a".repeat(500)).unwrap().len(), MAX_CHAT);
}
