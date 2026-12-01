//! The pay axis: how band indices map to money.
//!
//! Geometric, not linear. What people compare about pay is proportional, so a
//! band is a fixed percentage step and the axis covers a tenfold span in the
//! same number of bands it would otherwise cover a narrow one.
//!
//! The band count is chosen for resolution rather than for privacy: leakage is
//! a share of what the other party did not already know, so a finer axis costs
//! them a smaller share. That makes resolution and privacy align here instead
//! of trading off, which is the opposite of the usual arrangement.

use crate::BANDS;

pub const PAY_FLOOR: f64 = 30_000.0;
pub const PAY_CEILING: f64 = 2_000_000.0;

/// Multiplier from one band's floor to the next. About 3.7% at sixty-four
/// bands across a tenfold span.
fn step() -> f64 {
    (PAY_CEILING / PAY_FLOOR).powf(1.0 / BANDS as f64)
}

/// Lower and upper pay for a band, or `None` off the axis.
pub fn band_bounds(band: u8) -> Option<(f64, f64)> {
    if !(1..=BANDS).contains(&band) {
        return None;
    }
    let step = step();
    let lower = PAY_FLOOR * step.powi(i32::from(band) - 1);
    Some((lower, lower * step))
}

/// The band containing a figure, or `None` off the axis.
///
/// Boundaries belong to the lower band, so a figure exactly on a band's upper
/// bound reads as the band below. The ceiling itself is the one exception,
/// since there is no band above it to take it.
pub fn band_for_pay(pay: f64) -> Option<u8> {
    if !(PAY_FLOOR..=PAY_CEILING).contains(&pay) {
        return None;
    }
    let offset = (pay / PAY_FLOOR).ln() / step().ln();
    let band = (offset.floor() as i64 + 1).clamp(1, i64::from(BANDS));
    Some(band as u8)
}
