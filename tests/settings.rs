use typefever::settings::Palette;

#[test]
fn the_two_teams_never_look_alike() {
    for p in Palette::presets() {
        let (a, b) = (p.accent.0, p.rival().0);
        let far: i32 = (0..3).map(|i| (i32::from(a[i]) - i32::from(b[i])).abs()).sum();
        assert!(far > 120, "{}: {far}", p.name);
    }
}
