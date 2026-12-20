use mountkeep_core::outcome;

#[test]
fn statuses_have_their_documented_meaning() {
    for done in [0, 17] {
        assert_eq!(outcome(done), Ok(()), "{done}");
    }
}
