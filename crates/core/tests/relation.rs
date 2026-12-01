use bracket_core::{Range, Relation};

fn r(lo: u8, hi: u8) -> Range {
    Range::new(lo, hi).expect("test range must be valid")
}

#[test]
fn a_range_wholly_higher_sits_above() {
    assert_eq!(r(3, 5).relation_to(r(8, 10)), Relation::Above);
}

#[test]
fn a_range_wholly_lower_sits_below() {
    assert_eq!(r(8, 10).relation_to(r(3, 5)), Relation::Below);
}

#[test]
fn touching_at_a_single_band_is_not_disjoint() {
    assert_ne!(r(3, 5).relation_to(r(5, 9)), Relation::Above);
    assert_ne!(r(5, 9).relation_to(r(3, 5)), Relation::Below);
}

#[test]
fn a_range_containing_mine_brackets_it() {
    assert_eq!(r(5, 7).relation_to(r(3, 9)), Relation::Brackets);
}

#[test]
fn identical_ranges_bracket_rather_than_matching() {
    assert_eq!(r(5, 7).relation_to(r(5, 7)), Relation::Brackets);
}

#[test]
fn a_range_within_mine_sits_inside() {
    assert_eq!(r(3, 9).relation_to(r(5, 7)), Relation::Inside);
}

#[test]
fn overlapping_above_my_top_covers_my_upper_limit() {
    assert_eq!(r(5, 9).relation_to(r(7, 12)), Relation::CoversUpper);
}

#[test]
fn overlapping_below_my_bottom_covers_my_lower_limit() {
    assert_eq!(r(5, 9).relation_to(r(2, 7)), Relation::CoversLower);
}
