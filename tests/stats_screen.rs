use typefever::stats_screen::date;

#[test]
fn dates() {
    assert_eq!(date(0), "Jan 1, 1970");
    assert_eq!(date(1_797_610_963), "Dec 18, 2026");
    assert_eq!(date(951_782_400), "Feb 29, 2000");
}
