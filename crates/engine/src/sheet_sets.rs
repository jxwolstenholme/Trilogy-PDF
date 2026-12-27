//! Compare two sets of drawings: read each sheet's drawing number, pair the sheets of the older set with those of the
//! newer one, check what changed on each pair, and make one new document with a summary and an overlay of every pair.
//!
//! The steps are apart so that a person can correct the pairs before anything is compared: [`read_set`] reads the
//! numbers, [`Pairing::of`] pairs the sheets, and [`SetsJob::run`] compares and overlays them. Each takes the files'
//! bytes and no session, so it runs on a worker thread.

mod check;
mod likeness;
mod number;
mod pairing;
mod run;

pub use number::{Clues, Doubt, Frame, NumberSource, SheetNumber, Word, read_number};
pub use pairing::{Pairing, PairingRow, RowFlag, Settled};
pub use run::{DrawingSet, MAX_SHEETS, SetFile, SetsJob, SetsOptions, SetsOutcome, Sheet, SheetResult, SheetStatus, read_set, same_files};

#[cfg(test)]
mod tests;
