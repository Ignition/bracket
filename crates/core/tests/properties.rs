//! The properties the design rests on, proved by exhaustion.
//!
//! Every claim here is ordinal: it turns on how the four endpoints sort, never
//! on which bands they happen to be. Exhausting a small universe of positions
//! therefore exhausts the property for any axis, and reaches the same
//! conclusion as running the real axis' four thousand admissible ranges
//! against each other, which is nineteen million pairings.
//!
//! The claims that are genuinely about the size of the real axis are marked
//! exhaustive and do use `Range::all`.

use bracket_core::{Comparisons, Range, Relation};

/// Positions in the ordinal universe. Enough that every arrangement of two
/// ranges occurs, nested, touching, overlapping and disjoint alike, with room
/// for the widths to differ on either side.
const POSITIONS: u8 = 16;

fn ranges() -> impl Iterator<Item = Range> + Clone {
    (1..=POSITIONS).flat_map(|lo| {
        (lo..=POSITIONS).map(move |hi| Range::new(lo, hi).expect("inside the width cap"))
    })
}

fn pairs() -> impl Iterator<Item = (Range, Range)> {
    ranges().flat_map(|a| ranges().map(move |b| (a, b)))
}

/// C1.1. The protocol transmits only these four comparisons, so if the relation
/// were not a function of them the whole bit-decomposition design would be
/// undersized. Note they must be three-valued: a boolean `<=` loses the
/// distinction between less-than and equal, which is exactly what separates
/// `Brackets` from `CoversUpper`.
#[test]
fn the_relation_is_determined_by_the_four_endpoint_comparisons() {
    for (a, b) in pairs() {
        let via_comparisons = Comparisons::between(a, b).relation();
        assert_eq!(
            via_comparisons,
            a.relation_to(b),
            "comparisons disagreed with the direct relation for {a:?} and {b:?}"
        );
    }
}

/// C4.3. The reason the protocol has to be interactive. The domain is small
/// enough that the answers a range gives against every possible probe identify
/// it uniquely, so any party able to evaluate the relation locally against
/// candidate inputs recovers the other's range exactly. A friend must therefore
/// be unable to evaluate without a reply from the round holder, which is what
/// makes the one-query-per-round budget enforceable rather than aspirational.
#[test]
// Quadratic in the number of admissible ranges, which the axis fixes. A claim
// about the real axis rather than about the ordinal algebra, so it cannot be
// shrunk; it is run deliberately instead.
#[ignore = "quadratic in the admissible domain; run with --ignored"]
fn probing_against_every_candidate_identifies_a_range_uniquely() {
    let mut signatures: std::collections::HashMap<Vec<Relation>, Range> = Default::default();
    for mine in Range::all() {
        let signature: Vec<Relation> = Range::all().map(|probe| mine.relation_to(probe)).collect();
        if let Some(other) = signatures.insert(signature, mine) {
            panic!("{mine:?} and {other:?} are indistinguishable under full probing");
        }
    }
    assert_eq!(signatures.len(), Range::all().count());
}

/// Each party is told the relation from their own side, and those two readings
/// must be consistent mirrors of each other, or the symmetric output would show
/// the two of you contradictory things. The identical case is the sole and
/// deliberate exception: both sides read `Brackets`, which is still consistent,
/// just not dual.
#[test]
fn readings_from_the_two_sides_mirror_each_other_except_when_identical() {
    fn mirror(relation: Relation) -> Relation {
        match relation {
            Relation::Above => Relation::Below,
            Relation::Below => Relation::Above,
            Relation::Brackets => Relation::Inside,
            Relation::Inside => Relation::Brackets,
            Relation::CoversUpper => Relation::CoversLower,
            Relation::CoversLower => Relation::CoversUpper,
        }
    }

    for (a, b) in pairs() {
        let mirrored = b.relation_to(a) == mirror(a.relation_to(b));
        assert_eq!(
            mirrored,
            a != b,
            "mirroring held exactly when the ranges differ, but not for \
             {a:?} and {b:?}"
        );
    }
}

/// A partial overlap requires both endpoints to differ. Containment claims
/// every case where either pair of endpoints coincides, so by the time a pair
/// is classified as covering one limit, neither endpoint can be shared. This is
/// why the final discrimination in the relation can be written with a strict or
/// a non-strict comparison interchangeably, and pinning it here stops that
/// looking like missing coverage.
#[test]
fn covering_one_limit_implies_both_endpoints_differ() {
    for (a, b) in pairs() {
        if matches!(
            a.relation_to(b),
            Relation::CoversUpper | Relation::CoversLower
        ) {
            assert_ne!(a.lo(), b.lo(), "shared low endpoint for {a:?} and {b:?}");
            assert_ne!(a.hi(), b.hi(), "shared high endpoint for {a:?} and {b:?}");
        }
    }
}

/// The output alphabet is exactly six, which is what bounds the leakage per
/// query. A category that could never occur would make the protocol transmit a
/// distinction it never uses; one that occurred but was unreachable here would
/// mean the reference and the protocol disagree about the alphabet.
#[test]
fn every_relation_is_reachable() {
    for relation in Relation::ALL {
        assert!(
            pairs().any(|(a, b)| a.relation_to(b) == relation),
            "{relation:?} is never produced by any pair of ranges"
        );
    }
}

/// The asker holds four comparisons and must work out what the answerer sees,
/// without ever learning the answerer's endpoints. Mirroring the comparisons
/// has to give exactly the relation the answerer would compute for itself, or
/// the two sides would be told inconsistent things.
#[test]
fn mirrored_comparisons_give_the_other_sides_relation() {
    for (a, b) in pairs() {
        assert_eq!(
            Comparisons::between(a, b).mirrored().relation(),
            b.relation_to(a),
            "mirroring disagreed with the answerer's own reading for {a:?} and {b:?}"
        );
    }
}

#[test]
fn mirroring_twice_is_the_identity() {
    for (a, b) in pairs() {
        let once = Comparisons::between(a, b);
        assert_eq!(once.mirrored().mirrored(), once);
    }
}

/// C1.2. Every one of the four comparisons is necessary: for each of the four
/// ways to drop one, some pair of ranges becomes indistinguishable from another
/// with a different relation. Without this, the protocol would be transmitting
/// more than it needs to.
#[test]
fn no_three_of_the_four_comparisons_suffice() {
    type Project = fn(Comparisons) -> [core::cmp::Ordering; 3];
    let projections: [(&str, Project); 4] = [
        ("without lo_lo", |c| [c.lo_hi(), c.hi_lo(), c.hi_hi()]),
        ("without lo_hi", |c| [c.lo_lo(), c.hi_lo(), c.hi_hi()]),
        ("without hi_lo", |c| [c.lo_lo(), c.lo_hi(), c.hi_hi()]),
        ("without hi_hi", |c| [c.lo_lo(), c.lo_hi(), c.hi_lo()]),
    ];

    for (name, project) in projections {
        let mut seen: std::collections::HashMap<[core::cmp::Ordering; 3], Relation> =
            Default::default();
        let mut collided = false;
        for (a, b) in pairs() {
            let key = project(Comparisons::between(a, b));
            let relation = a.relation_to(b);
            match seen.get(&key) {
                Some(previous) if *previous != relation => collided = true,
                _ => {
                    seen.insert(key, relation);
                }
            }
        }
        assert!(
            collided,
            "dropping a comparison ({name}) still determined the relation, \
             so the protocol transmits more than it needs"
        );
    }
}

/// C4.4. This is what lets exact agreement be revealed only by both parties
/// choosing to compare notes: individually, `Brackets` is ambiguous between a
/// strict bracketing and an exact match, and the ambiguity resolves only when
/// both sides report it.
#[test]
fn mutual_bracketing_happens_only_for_identical_ranges() {
    for (a, b) in pairs() {
        let mutual =
            a.relation_to(b) == Relation::Brackets && b.relation_to(a) == Relation::Brackets;
        assert_eq!(
            mutual,
            a == b,
            "mutual bracketing disagreed with identity for {a:?} and {b:?}"
        );
    }
}
