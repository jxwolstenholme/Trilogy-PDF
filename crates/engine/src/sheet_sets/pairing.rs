//! Which sheet of the older set goes with which of the newer one: paired by drawing number, then corrected by a person.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::SheetNumber;

/// Why a sheet that has no partner may still have one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowFlag {
    /// Another sheet has the same drawing number, so which one goes with which is not guessed.
    SameNumber,
    /// No drawing number was found on the sheet.
    NoNumber,
    /// The number of a sheet in the row may have been read wrongly.
    Doubtful,
}

/// How a person settled a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// By looking at this one row.
    One,
    /// Along with every other doubtful pair, at once.
    Together,
}

/// A pair of sheets, or a sheet on its own, by their places in their sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairingRow {
    pub old: Option<usize>,
    pub new: Option<usize>,
    /// Whether to compare it; a sheet left out is named as such in the summary.
    pub include: bool,
    /// How a person has said that the row is right as it is, if one has.
    pub settled: Option<Settled>,
}

/// The sheets of two sets, each in exactly one row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pairing {
    rows: Vec<PairingRow>,
    /// Each sheet's number as a sort key and its flag while it is alone: the older set's, the newer one's.
    sheets: [Vec<(Vec<String>, Option<RowFlag>)>; 2],
}

/// Drawing numbers in the order a register lists them: runs of digits by value.
fn by_number(a: &[String], b: &[String]) -> Ordering {
    let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.trim_start_matches('0').to_owned());
    for (x, y) in a.iter().zip(b) {
        let order = match (number(x), number(y)) {
            (Some(p), Some(q)) => p.len().cmp(&q.len()).then_with(|| p.cmp(&q)),
            _ => x.cmp(y),
        };
        if order.is_ne() {
            return order.then_with(|| x.cmp(y));
        }
    }
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// Whether two numbers differ only in what may be a revision at their end: one letter, or the count after a `P`, `C` or `T`.
fn near_miss(a: &[String], b: &[String]) -> bool {
    let (Some((x, a)), Some((y, b))) = (a.split_last(), b.split_last()) else { return false };
    let letter = |s: &str| s.chars().count() == 1 && s.chars().all(char::is_alphabetic);
    let count = |s: &str| s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit());
    let revised = matches!(a, [_, .., mark] if matches!(mark.as_str(), "P" | "C" | "T"));
    x != y && a == b && ((a.len() >= 2 && letter(x) && letter(y)) || (revised && count(x) && count(y)))
}

impl Pairing {
    /// Pairs the sheets whose drawing number is on exactly one sheet of each set. A number that more than one sheet of a
    /// set has pairs none of them.
    pub fn of(old: &[Option<SheetNumber>], new: &[Option<SheetNumber>]) -> Self {
        let keys = |set: &[Option<SheetNumber>]| set.iter().map(|n| n.as_ref().map(SheetNumber::key).unwrap_or_default()).collect::<Vec<_>>();
        let doubts = [old, new].map(|set| set.iter().map(|n| n.as_ref().is_some_and(|n| n.doubt.is_some())).collect::<Vec<_>>());
        let (old, new) = (keys(old), keys(new));
        let mut places: HashMap<&[String], [Vec<usize>; 2]> = HashMap::new();
        for (i, key) in old.iter().enumerate() {
            places.entry(key).or_default()[0].push(i);
        }
        for (i, key) in new.iter().enumerate() {
            places.entry(key).or_default()[1].push(i);
        }
        let flag = |key: &Vec<String>| match places.get(key.as_slice()) {
            _ if key.is_empty() => Some(RowFlag::NoNumber),
            Some([a, b]) if a.len() > 1 || b.len() > 1 => Some(RowFlag::SameNumber),
            _ => None,
        };
        let doubtful = doubts.map(|set| set.into_iter().map(|d| d.then_some(RowFlag::Doubtful)));
        let [one, other] = doubtful.map(Iterator::collect::<Vec<_>>);
        let sheets =
            [(&old, one), (&new, other)].map(|(set, doubts)| set.iter().zip(doubts).map(|(key, d)| (key.clone(), flag(key).or(d))).collect());
        let mut rows = Vec::new();
        for (key, [a, b]) in &places {
            match (a.as_slice(), b.as_slice()) {
                ([one], [other]) if !key.is_empty() => rows.push(PairingRow { old: Some(*one), new: Some(*other), include: true, settled: None }),
                _ => {
                    rows.extend(a.iter().map(|i| PairingRow { old: Some(*i), new: None, include: true, settled: None }));
                    rows.extend(b.iter().map(|i| PairingRow { old: None, new: Some(*i), include: true, settled: None }));
                }
            }
        }
        let mut out = Self { rows, sheets };
        out.sort();
        out
    }

    /// The rows, in drawing number order, the sheets without a number last.
    pub fn rows(&self) -> &[PairingRow] {
        &self.rows
    }

    /// Why `row` needs a person: a sheet on its own that may have a partner after all, or a number that may have been read
    /// wrongly. Nothing is concluded from such a row until it is settled, by [`Self::pair`] or [`Self::confirm`].
    pub fn flag(&self, row: usize) -> Option<RowFlag> {
        self.rows.get(row).filter(|r| r.settled.is_none()).and_then(|r| self.flagged(r))
    }

    /// Why `row` needed a person before one settled it.
    pub fn flagged(&self, row: &PairingRow) -> Option<RowFlag> {
        let [old, new] = &self.sheets;
        let of = |set: &[(Vec<String>, Option<RowFlag>)], i: Option<usize>| i.and_then(|i| set.get(i)).and_then(|s| s.1);
        of(old, row.old).or_else(|| of(new, row.new))
    }

    /// Whether `row` pairs two sheets whose numbers are not the same: a person matched them.
    pub fn differs(&self, row: &PairingRow) -> bool {
        let key = |set: &[(Vec<String>, Option<RowFlag>)], i: Option<usize>| i.and_then(|i| set.get(i)).map(|s| s.0.clone());
        let [old, new] = &self.sheets;
        matches!((key(old, row.old), key(new, row.new)), (Some(a), Some(b)) if a != b)
    }

    /// Pairs sheet `old` of the older set with sheet `new` of the newer one. A sheet either was paired with stays, on its
    /// own. `false` when there is no such sheet.
    pub fn pair(&mut self, old: usize, new: usize) -> bool {
        if old >= self.sheets[0].len() || new >= self.sheets[1].len() {
            return false;
        }
        for row in &mut self.rows {
            if row.old == Some(old) {
                (row.old, row.settled) = (None, None);
            }
            if row.new == Some(new) {
                (row.new, row.settled) = (None, None);
            }
        }
        self.rows.retain(|r| r.old.is_some() || r.new.is_some());
        self.rows.push(PairingRow { old: Some(old), new: Some(new), include: true, settled: Some(Settled::One) });
        self.sort();
        true
    }

    /// Parts the pair in `row`, leaving both its sheets on their own. `false` when it is no pair.
    pub fn part(&mut self, row: usize) -> bool {
        let Some(at) = self.rows.get_mut(row).filter(|r| r.old.is_some() && r.new.is_some()) else { return false };
        at.settled = None;
        let alone = PairingRow { old: None, ..*at };
        at.new = None;
        self.rows.push(alone);
        self.sort();
        true
    }

    /// Notes that a person has said `row` is right as it is, or takes that back.
    pub fn confirm(&mut self, row: usize, on: bool) {
        if let Some(row) = self.rows.get_mut(row) {
            row.settled = on.then_some(Settled::One);
        }
    }

    /// Notes that a person has said every doubtful pair is right, without a word on any one of them.
    pub fn confirm_all(&mut self) {
        for at in 0..self.rows.len() {
            let doubtful = self.flag(at) == Some(RowFlag::Doubtful);
            if let Some(row) = self.rows.get_mut(at).filter(|r| doubtful && r.old.is_some() && r.new.is_some()) {
                row.settled = Some(Settled::Together);
            }
        }
    }

    /// The sheet on its own in the other set that may be the one on its own in `row` under another revision: their numbers
    /// differ only in a last letter or `P01`, which could be the revision or part of the number.
    pub fn kin(&self, row: usize) -> Option<usize> {
        let [old, new] = &self.sheets;
        let (key, other) = match self.rows.get(row)? {
            PairingRow { old: Some(i), new: None, .. } => (&old.get(*i)?.0, new),
            PairingRow { old: None, new: Some(i), .. } => (&new.get(*i)?.0, old),
            _ => return None,
        };
        let is_old = std::ptr::eq(other, old);
        let near = self.rows.iter().filter_map(|r| match r {
            PairingRow { old: Some(i), new: None, .. } if is_old => Some(*i),
            PairingRow { old: None, new: Some(i), .. } if !is_old => Some(*i),
            _ => None,
        });
        let mut near = near.filter(|i| other.get(*i).is_some_and(|(k, _)| near_miss(key, k)));
        near.next().filter(|_| near.next().is_none())
    }

    /// Leaves the sheets of `row` out of the comparison, or takes them back in.
    pub fn set_included(&mut self, row: usize, on: bool) {
        if let Some(row) = self.rows.get_mut(row) {
            row.include = on;
        }
    }

    fn sort(&mut self) {
        let [old, new] = &self.sheets;
        let key = |r: &PairingRow| {
            let of = |set: &'_ [(Vec<String>, Option<RowFlag>)], i: Option<usize>| {
                i.and_then(|i| set.get(i)).map(|s| s.0.clone()).filter(|k| !k.is_empty())
            };
            of(new, r.new).or_else(|| of(old, r.old))
        };
        self.rows.sort_by_cached_key(|r| {
            let key = key(r);
            (key.is_none(), Order(key.unwrap_or_default()), r.new.is_some() && r.old.is_none(), r.old, r.new)
        });
    }
}

/// A number that sorts by [`by_number`].
#[derive(PartialEq, Eq)]
struct Order(Vec<String>);

impl PartialOrd for Order {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Order {
    fn cmp(&self, other: &Self) -> Ordering {
        by_number(&self.0, &other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet_sets::NumberSource;

    fn set(numbers: &[&str]) -> Vec<Option<SheetNumber>> {
        numbers
            .iter()
            .map(|n| (!n.is_empty()).then(|| SheetNumber { number: (*n).into(), revision: None, source: NumberSource::TitleBlock, doubt: None }))
            .collect()
    }

    fn pairs(p: &Pairing) -> Vec<(Option<usize>, Option<usize>)> {
        p.rows().iter().map(|r| (r.old, r.new)).collect()
    }

    #[test]
    fn sheets_pair_by_number_in_number_order_with_the_unmatched_among_them() {
        let p = Pairing::of(&set(&["A-10", "A-2", "A-3"]), &set(&["A-2", "A10", "A-4"]));
        assert_eq!(pairs(&p), [(Some(1), Some(0)), (Some(2), None), (None, Some(2)), (Some(0), Some(1))]);
        assert!(p.rows().iter().all(|r| r.include));
        assert!((0..4).all(|i| p.flag(i).is_none()));
    }

    #[test]
    fn a_number_used_twice_in_a_set_is_flagged_and_never_paired() {
        for (old, new) in [(vec!["A-1", "A1"], vec!["A-1"]), (vec!["A-1"], vec!["A-1", "A-1"]), (vec!["A-1", "A-1"], vec!["A-1", "A-1"])] {
            let p = Pairing::of(&set(&old), &set(&new));
            assert_eq!(p.rows().len(), old.len() + new.len(), "each on its own");
            assert!((0..p.rows().len()).all(|i| p.flag(i) == Some(RowFlag::SameNumber)));
        }
        // A person's own pair settles the two sheets in it, and the one left is still in doubt.
        let mut p = Pairing::of(&set(&["A-1", "A-1"]), &set(&["A-1"]));
        assert!(p.pair(1, 0));
        let at = p.rows().iter().position(|r| r.new == Some(0)).unwrap();
        assert_eq!((p.rows()[at].old, p.flag(at)), (Some(1), None));
        assert_eq!(p.flag(1 - at), Some(RowFlag::SameNumber));
    }

    #[test]
    fn a_sheet_without_a_number_is_listed_last_and_flagged() {
        let p = Pairing::of(&set(&["", "A-1"]), &set(&["A-1", ""]));
        assert_eq!(pairs(&p), [(Some(1), Some(0)), (Some(0), None), (None, Some(1))]);
        assert_eq!((p.flag(0), p.flag(1), p.flag(2)), (None, Some(RowFlag::NoNumber), Some(RowFlag::NoNumber)));
    }

    #[test]
    fn a_pair_can_be_corrected_parted_and_left_out_and_no_sheet_is_lost() {
        let mut p = Pairing::of(&set(&["A-1", "A-2"]), &set(&["A-1", "A-2"]));
        assert!(p.pair(0, 1));
        let mut all = pairs(&p);
        all.sort();
        assert_eq!(all, [(None, Some(0)), (Some(0), Some(1)), (Some(1), None)]);
        let row = p.rows().iter().position(|r| r.old == Some(0)).unwrap();
        assert!(p.part(row));
        assert_eq!(p.rows().len(), 4);
        assert!(!p.part(0), "nothing to part");
        p.set_included(0, false);
        assert_eq!(p.rows().iter().filter(|r| r.include).count(), 3);
        let before = p.clone();
        assert!(!p.pair(9, 0) && !p.pair(0, 9) && !p.part(99));
        p.set_included(99, false);
        assert_eq!(p, before);
    }

    fn doubtful(mut set: Vec<Option<SheetNumber>>, at: usize) -> Vec<Option<SheetNumber>> {
        if let Some(number) = &mut set[at] {
            number.doubt = Some(crate::sheet_sets::Doubt::Weak);
        }
        set
    }

    #[test]
    fn a_doubtful_number_waits_for_a_person_whether_it_has_a_partner_or_not() {
        for (old, new) in [
            (doubtful(set(&["A-1", "A-2"]), 0), set(&["A-1", "A-2"])),
            (set(&["A-1", "A-2"]), doubtful(set(&["A-1", "A-2"]), 0)),
            (doubtful(set(&["A-1", "A-2"]), 0), set(&["A-2"])),
        ] {
            let mut p = Pairing::of(&old, &new);
            assert_eq!((p.flag(0), p.flag(1)), (Some(RowFlag::Doubtful), None), "{p:?}");
            p.confirm(0, true);
            assert_eq!(p.flag(0), None);
            p.confirm(0, false);
            assert_eq!(p.flag(0), Some(RowFlag::Doubtful));
            p.confirm(99, true);
        }
        // Pairing by hand is a person's word, and parting takes it back.
        let mut p = Pairing::of(&doubtful(set(&["A-1"]), 0), &set(&["A-2"]));
        assert!(p.pair(0, 0) && p.flag(0).is_none());
        assert!(p.part(0) && (0..2).any(|i| p.flag(i) == Some(RowFlag::Doubtful)));
        // A sheet without a number that a person says has no partner has none.
        let mut p = Pairing::of(&set(&[""]), &[]);
        p.confirm(0, true);
        assert_eq!(p.flag(0), None);
    }

    #[test]
    fn a_last_letter_that_may_be_the_revision_points_to_the_other_sheet() {
        let kin = |old: &[&str], new: &[&str]| {
            let p = Pairing::of(&set(old), &set(new));
            let at = p.rows().iter().position(|r| r.old == Some(0)).unwrap();
            p.kin(at)
        };
        assert_eq!(kin(&["1234-A-101-C"], &["1234-A-102-D", "1234-A-101-D"]), Some(1));
        assert_eq!(kin(&["2205-P01"], &["2205-P02"]), Some(0));
        assert_eq!(kin(&["1234-A-101-C"], &["1234-A-101-D", "1234-A-101-E"]), None, "which of them?");
        assert_eq!(kin(&["A-101"], &["A-102"]), None);
        assert_eq!(kin(&["1234-A-101-C"], &["1234-A-101-C"]), None, "it is paired");
        assert_eq!(kin(&["A"], &["B"]), None);
    }

    #[test]
    fn confirming_all_settles_the_doubtful_pairs_and_only_them() {
        let old = doubtful(doubtful(set(&["A-1", "A-2", "A-3", ""]), 0), 2);
        let mut p = Pairing::of(&old, &set(&["A-1", "A-2"]));
        p.confirm_all();
        let settled: Vec<_> = p.rows().iter().map(|r| r.settled).collect();
        assert_eq!(settled, [Some(Settled::Together), None, None, None], "{p:?}");
        p.confirm(0, true);
        assert_eq!(p.rows()[0].settled, Some(Settled::One));
    }
}
