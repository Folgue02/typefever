use typefever::race::*;

fn type_str(race: &mut Race, s: &str, start: f64, step: f64) -> f64 {
    let mut t = start;
    for c in s.chars() {
        race.type_char(c, t);
        t += step;
    }
    t
}

#[test]
fn perfect_race_finishes_with_full_accuracy() {
    let mut race = Race::new("hello world");
    // 11 chars over 6 seconds → (11/5) / (6/60) = 22 wpm
    type_str(&mut race, "hello world", 0.0, 0.6);
    assert!(race.is_finished());
    let r = race.result().unwrap();
    assert_eq!(r.accuracy, 1.0);
    assert!((r.seconds - 6.0).abs() < 1e-9);
    assert!((r.wpm - 22.0).abs() < 1e-9);
}

#[test]
fn errors_must_be_fixed_before_finishing() {
    let mut race = Race::new("abc");
    assert_eq!(race.type_char('a', 0.0), Keystroke::Correct);
    assert_eq!(race.type_char('x', 1.0), Keystroke::Wrong);
    // Even the right letter counts as wrong while an error is pending.
    assert_eq!(race.type_char('c', 2.0), Keystroke::Wrong);
    assert!(!race.is_finished());
    assert_eq!(race.correct_len(), 1);
    race.backspace(2.5);
    race.backspace(2.5);
    type_str(&mut race, "bc", 3.0, 1.0);
    assert!(race.is_finished());
    assert_eq!(race.missed.get(&'b'), Some(&1));
    assert_eq!(race.missed.len(), 1);
    // 5 keystrokes, 2 wrong
    assert!((race.accuracy() - 0.6).abs() < 1e-9);
}

#[test]
fn wrong_tail_is_capped() {
    let mut race = Race::new("a".repeat(50).as_str());
    for _ in 0..MAX_WRONG_TAIL {
        assert_eq!(race.type_char('z', 0.0), Keystroke::Wrong);
    }
    assert_eq!(race.type_char('z', 0.0), Keystroke::Ignored);
}

#[test]
fn timed_race_ends_on_the_clock() {
    let mut race = Race::timed("abcdefghijklmnopqrstuvwxyz", 10.0);
    type_str(&mut race, "abcde", 0.0, 1.0);
    assert!(!race.is_finished());
    assert_eq!(race.remaining(6.0), Some(4.0));
    race.tick(10.5);
    assert!(race.is_finished());
    // Keys after the end don't count.
    assert_eq!(race.type_char('f', 11.0), Keystroke::Ignored);
    let r = race.result().unwrap();
    assert!((r.seconds - 10.0).abs() < 1e-9);
    // 5 chars in 10 s → (5/5) / (10/60) = 6 wpm
    assert!((r.wpm - 6.0).abs() < 1e-9);
}

#[test]
fn delete_word_removes_current_word() {
    let mut race = Race::new("one two three");
    type_str(&mut race, "one tw", 0.0, 0.1);
    race.delete_word(1.0);
    assert_eq!(race.typed_len(), 4);
    race.delete_word(1.0);
    assert_eq!(race.typed_len(), 0);
}

#[test]
fn replaying_inputs_rebuilds_the_race() {
    let mut race = Race::new("ab cd");
    race.type_char('a', 10.0);
    race.type_char('x', 10.3);
    race.backspace(10.5);
    type_str(&mut race, "b cd", 10.8, 0.25);
    let r = race.result().unwrap();
    let mut copy = Race::new("ab cd");
    for i in &r.inputs {
        copy.apply(*i);
    }
    let c = copy.result().unwrap();
    assert_eq!(c.errors, r.errors);
    assert!((c.seconds - r.seconds).abs() < 0.002);
    assert_eq!(r.inputs[2], Input(500, BACKSPACE));
}

#[test]
fn samples_once_per_second() {
    let mut race = Race::new("abcdefghij");
    race.type_char('a', 0.0);
    for i in 1..=30 {
        race.tick(f64::from(i) * 0.1);
    }
    assert_eq!(race.samples.len(), 3);
}
