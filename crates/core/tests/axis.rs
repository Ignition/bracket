use bracket_core::{band_bounds, band_for_pay, Range, RangeError, BANDS, MAX_WIDTH};

/// Pay is compared proportionally, not in absolute pounds: ten percent means
/// about the same thing at forty thousand as at two hundred. So the axis is
/// geometric, and a band is a fixed percentage step rather than a fixed sum.
#[test]
fn the_axis_spans_the_configured_pay_range() {
    let (floor, _) = band_bounds(1).expect("band one exists");
    let (_, ceiling) = band_bounds(BANDS).expect("the top band exists");
    assert_eq!(floor.round() as u64, 30_000);
    assert_eq!(ceiling.round() as u64, 2_000_000);
}

#[test]
fn every_band_is_the_same_proportional_step() {
    let (first_lo, first_hi) = band_bounds(1).unwrap();
    let expected = first_hi / first_lo;
    for band in 1..=BANDS {
        let (lo, hi) = band_bounds(band).unwrap();
        let ratio = hi / lo;
        assert!(
            (ratio - expected).abs() < 1e-9,
            "band {band} steps by {ratio}, not {expected}"
        );
    }
}

#[test]
fn bands_are_contiguous_and_ordered() {
    for band in 1..BANDS {
        let (_, hi) = band_bounds(band).unwrap();
        let (next_lo, _) = band_bounds(band + 1).unwrap();
        assert!(
            (hi - next_lo).abs() < 1e-6,
            "band {band} ends at {hi} but band {} starts at {next_lo}",
            band + 1
        );
    }
}

#[test]
fn bands_off_the_axis_have_no_bounds() {
    assert!(band_bounds(0).is_none());
    assert!(band_bounds(BANDS + 1).is_none());
}

/// Entering a figure has to land in the band containing it, or the UI and the
/// protocol would disagree about what someone said.
#[test]
fn a_figure_lands_in_the_band_that_contains_it() {
    for band in 1..=BANDS {
        let (lo, hi) = band_bounds(band).unwrap();
        let middle = (lo * hi).sqrt();
        assert_eq!(
            band_for_pay(middle),
            Some(band),
            "the midpoint of band {band} did not land in it"
        );
    }
}

#[test]
fn a_figure_off_the_axis_has_no_band() {
    assert_eq!(band_for_pay(29_999.0), None);
    assert_eq!(band_for_pay(2_000_001.0), None);
}

/// An unbounded range is not an answer: "somewhere between thirty thousand and
/// two million" says nothing, and the width cap is what makes someone
/// commit to a view. It is not a privacy measure; width caps were measured not
/// to help against probing.
#[test]
fn a_range_wider_than_the_cap_is_refused() {
    assert!(Range::new(1, MAX_WIDTH).is_ok());
    assert_eq!(
        Range::new(1, MAX_WIDTH + 1),
        Err(RangeError::TooWide {
            width: MAX_WIDTH + 1
        })
    );
}

/// The encoded width has to cover every band, or endpoints would silently wrap
/// and the comparison would answer about the wrong value. Guards against a
/// future change of band count quietly undersizing the encoding.
#[test]
fn the_encoding_covers_every_band() {
    let representable = 1u32 << bracket_core::ENDPOINT_BITS;
    assert!(
        representable >= u32::from(BANDS),
        "{} bits encode {representable} values, too few for {BANDS} bands",
        bracket_core::ENDPOINT_BITS
    );
    assert!(
        representable < u32::from(BANDS) * 2,
        "{} bits encode {representable} values for {BANDS} bands, which wastes \
         a whole bit of every link",
        bracket_core::ENDPOINT_BITS
    );
}

#[test]
fn the_cap_spans_a_usable_fraction_of_pay() {
    let (lo, _) = band_bounds(1).unwrap();
    let (_, hi) = band_bounds(MAX_WIDTH).unwrap();
    let span = hi / lo;
    assert!(
        (1.25..=1.5).contains(&span),
        "the widest range spans {span}x, which is not a plausible confidence \
         interval for what someone is worth"
    );
}
