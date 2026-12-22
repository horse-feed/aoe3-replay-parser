//! Name tables that depend on the game build, one generated file per build.
//!
//! Adding a build: make its file with tools/gen_tables.py, add it to `KNOWN` with
//! the builds it holds for, and add the build to `VERIFIED_BUILDS` once replays of
//! it pass tests/corpus.rs. Never change the entries of older builds.

mod b386756;
mod b608630;

pub struct Tables {
    pub build: u32,
    /// (ability, the unit it belongs to).
    pub abilities: &'static [(&'static str, &'static str)],
    pub powers: &'static [&'static str],
    pub civs: &'static [&'static str],
    pub cards: fn(civ_id: u32) -> Option<&'static phf::Map<&'static str, u16>>,
    /// (technology, nation, seconds it takes); the nation "-" goes back to the usual deck.
    pub revolutions: &'static [(&'static str, &'static str, u32)],
    /// (civ, nation or "" for all others, cards) that take the place of the deck.
    pub revolt_decks: &'static [(u32, &'static str, &'static [&'static str])],
}

/// First and last build each table is used for, oldest first.
static KNOWN: [(u32, u32, &Tables); 2] = [
    (386756, 386756, &b386756::TABLES),
    // The files are from 608630. 608482 is close, and its one replay agreed.
    (608482, 608630, &b608630::TABLES),
];

/// Builds whose replays were decoded completely and checked, oldest first.
pub const VERIFIED_BUILDS: [u32; 41] = [
    132601, 132912, 134624, 135159, 136097, 149565, 151394, 152776, 154583, 155704,
    158402, 158884, 160787, 161253, 169326, 170418, 174943, 178653, 181902, 185617,
    187932, 192285, 194071, 194799, 197298, 199293, 201020, 201696, 205665, 207050,
    208935, 214822, 226593, 234693, 254934, 270052, 305820, 357687, 386756, 608482, 608630,
];

pub const NEWEST_KNOWN_BUILD: u32 = VERIFIED_BUILDS[VERIFIED_BUILDS.len() - 1];

/// Tables that hold for this build. A build newer than all gets the newest, which
/// `parse_bytes` warns about; one in a gap gets none.
pub fn exact(build: u32) -> Option<&'static Tables> {
    let build = build.min(NEWEST_KNOWN_BUILD);
    KNOWN.iter().find(|(first, last, _)| (*first..=*last).contains(&build)).map(|k| k.2)
}

/// `exact`, or else the newest tables from before this build, or the oldest there are.
pub fn nearest(build: u32) -> &'static Tables {
    KNOWN.iter().rev().find(|(first, ..)| *first <= build).unwrap_or(&KNOWN[0]).2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_build_gets_its_own_tables() {
        assert_eq!(exact(386756).unwrap().build, 386756);
        assert_eq!(exact(608482).unwrap().build, 608630);
        assert_eq!(exact(608630).unwrap().build, 608630);
        assert_eq!(exact(999999).unwrap().build, 608630);
        assert!(exact(305820).is_none() && exact(500000).is_none());
        assert_eq!((nearest(234693).build, nearest(500000).build), (386756, 386756));
        assert!(VERIFIED_BUILDS.is_sorted());
    }
}
