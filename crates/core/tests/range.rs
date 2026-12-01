use bracket_core::{Range, RangeError, BANDS};

#[test]
fn a_range_cannot_run_backwards() {
    assert_eq!(Range::new(9, 4), Err(RangeError::Inverted { lo: 9, hi: 4 }));
}

#[test]
fn endpoints_must_sit_on_the_band_axis() {
    assert_eq!(Range::new(0, 4), Err(RangeError::OffAxis { band: 0 }));
    assert_eq!(
        Range::new(4, BANDS + 1),
        Err(RangeError::OffAxis { band: BANDS + 1 })
    );
    assert!(
        Range::new(BANDS, BANDS).is_ok(),
        "the topmost band is a valid range"
    );
}
