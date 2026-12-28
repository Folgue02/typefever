use typefever::race::{Race, MAX_WRONG_TAIL};
use typefever::typing::{first_line, CapsWatch};

fn caps(letters: &[(char, bool)]) -> bool {
    let mut w = CapsWatch::default();
    for &(c, shift) in letters {
        w.letter(c, shift);
    }
    w.is_on()
}

#[test]
fn caps_lock_shows_in_the_letters() {
    assert!(caps(&[('H', false), ('E', false)]));
    assert!(caps(&[('h', true), ('E', false)]), "shift turns capitals small while it's on");
    assert!(!caps(&[('H', true), ('e', false), ('l', false)]), "normal typing");
    assert!(!caps(&[('H', false), ('e', false)]), "one odd letter isn't enough");
    assert!(!caps(&[('H', false), ('E', false), ('l', false)]), "turned off again");
    assert!(caps(&[('H', false), (' ', false), (',', false), ('E', false)]), "other keys say nothing");
}

#[test]
fn long_text_stands_still_then_moves_on_two_lines() {
    let starts: Vec<usize> = (0..8).map(|l| first_line(l, 20, 3)).collect();
    assert_eq!(starts, [0, 0, 2, 2, 4, 4, 6, 6]);
}

#[test]
fn the_caret_is_always_in_view() {
    for total in 1..12 {
        for line in 0..total {
            let first = first_line(line, total, 3);
            assert!(first <= line && line < first + 3, "line {line} of {total}");
        }
    }
}

#[test]
fn blocked_until_a_mistake_is_deleted() {
    let mut race = Race::new(&"a".repeat(50));
    for _ in 0..MAX_WRONG_TAIL {
        assert!(!race.is_blocked());
        race.type_char('z', 0.0);
    }
    assert!(race.is_blocked());
    race.backspace(0.0);
    assert!(!race.is_blocked());
}
