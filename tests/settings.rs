use typefever::settings::{Palette, Rgb};

#[test]
fn the_two_teams_never_look_alike() {
    for p in Palette::presets() {
        let (a, b) = (p.accent.0, p.rival().0);
        let far: i32 = (0..3).map(|i| (i32::from(a[i]) - i32::from(b[i])).abs()).sum();
        assert!(far > 120, "{}: {far}", p.name);
    }
}

#[test]
fn a_saved_palette_gets_the_lighter_quiet_text() {
    let now = Palette::default();
    let mut saved = Palette { text_dim: Rgb::hex(0x6f7585), ..now.clone() };
    saved.refresh();
    assert_eq!(saved, now);
    // Another color stays as it is.
    let mut own = Palette { text_dim: Rgb::hex(0xabcdef), ..now };
    own.refresh();
    assert_eq!(own.text_dim, Rgb::hex(0xabcdef));
}
