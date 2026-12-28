use std::collections::HashSet;

use typefever::passages::{Deck, load};

#[test]
fn every_text_comes_once_before_any_repeats() {
    let mut deck = Deck::new(20, &[]);
    let mut before = None;
    for _ in 0..50 {
        let round: Vec<usize> = (0..20).map(|_| deck.deal()).collect();
        assert_eq!(round.iter().collect::<HashSet<_>>().len(), 20);
        assert_ne!(before, Some(round[0]), "not twice in a row");
        before = round.last().copied();
    }
    let mut one = Deck::new(1, &[0]);
    assert_eq!((one.deal(), one.deal()), (0, 0));
}

#[test]
fn texts_raced_before_the_game_was_closed_wait() {
    let raced: Vec<usize> = (0..60).collect();
    let mut deck = Deck::new(190, &raced);
    let first: HashSet<usize> = (0..130).map(|_| deck.deal()).collect();
    assert_eq!(first, (60..190).collect());
}

#[test]
fn the_texts_can_be_typed_and_told_apart() {
    let all = load();
    assert!(all.len() >= 190);
    for p in &all {
        assert!(p.chars().all(|c| c.is_ascii_alphanumeric() || " .,;:?!'\"-".contains(c)), "not on every keyboard: {p}");
        // Much shorter ones would be easy records.
        let words = p.split(' ').count();
        assert!((25..=70).contains(&words), "{words} words: {p}");
        // Else the server can't tell where one ends in a sprint.
        assert_eq!(all.iter().filter(|other| format!("{other} ").starts_with(&format!("{p} "))).count(), 1, "{p}");
    }
}
