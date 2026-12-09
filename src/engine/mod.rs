//! The enforcement engines. One compiled contract, two data representations:
//! [`row`] validates `serde_json` records (NDJSON checks, the stream gate),
//! [`arrow`] validates `RecordBatch` columns (Parquet/CSV checks, embedding
//! in Arrow-native pipelines; the `arrow` feature, on by default).

#[cfg(feature = "arrow")]
pub mod arrow;
pub mod row;

use std::collections::{HashMap, HashSet};

use crate::compile::CompiledModel;

/// What a `unique` rule may hold unless told otherwise (`covenant check
/// --unique-memory`): room for some five million short distinct values.
pub const DEFAULT_UNIQUE_BUDGET: u64 = 512 << 20;

/// What holding one more value costs beyond its text: a `String` in a hash
/// set's slot, the slots a set keeps spare and copies as it grows, and the
/// allocator's rounding. Measured with `covenant check`: 2 million
/// 36-character keys took 234 MiB at their peak, which this counts as 259.
const PER_VALUE: u64 = 100;

/// Cross-record state for `unique` fields: field index → set of canonical
/// value renderings seen so far. Exact and in memory, up to a budget of
/// bytes; nulls and absent values are exempt (documented in the spec).
///
/// Past the budget no value not seen before is held ([`Seen::Unheld`]), not
/// even a shorter one that would fit: memory stops growing, and a later
/// repeat of such a value is not caught, while a repeat of a value held
/// before the budget ran out still is. [`Self::new`] has no budget, as
/// before; Covenant's own checks use [`Self::with_budget`]. The [`Default`]
/// tracker tracks nothing and holds nothing.
#[derive(Debug, Default)]
pub struct UniqueTracker {
    seen: HashMap<usize, HashSet<String>>,
    /// What the held values cost, by [`PER_VALUE`] and their lengths.
    held: u64,
    /// The most the held values may cost; `None` is no limit.
    budget: Option<u64>,
    /// The first field a value went unheld for, once the budget ran out.
    spent: Option<usize>,
}

/// What [`UniqueTracker::observe`] made of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// Not seen before, and now held — or a field not tracked.
    New,
    /// Seen before: a uniqueness violation.
    Again,
    /// Not seen among the values held, and not held: the budget is spent, so
    /// whether it repeats is no longer known.
    Unheld,
}

impl UniqueTracker {
    /// Build a tracker with one set per `unique` field of `model`, with no
    /// budget: it holds every distinct value it sees. A caller that runs
    /// unattended over large inputs wants [`Self::with_budget`], and to watch
    /// [`Self::spent`].
    pub fn new(model: &CompiledModel) -> Self {
        Self::with_budget(model, None)
    }

    /// Build a tracker with one set per `unique` field of `model`, holding at
    /// most `budget` bytes of values (`None`: no limit).
    pub fn with_budget(model: &CompiledModel, budget: Option<u64>) -> Self {
        let mut seen = HashMap::new();
        for (idx, field) in model.fields.iter().enumerate() {
            if field.unique {
                seen.insert(idx, HashSet::new());
            }
        }
        UniqueTracker {
            seen,
            held: 0,
            budget,
            spent: None,
        }
    }

    /// Record `key` for the field at `field_idx`; returns false when the key
    /// was already present (i.e. a uniqueness violation). A key the budget
    /// leaves no room for reads as fresh: [`Self::observe`] tells it apart.
    pub fn insert(&mut self, field_idx: usize, key: &str) -> bool {
        self.observe(field_idx, key) != Seen::Again
    }

    /// Record `key` for the field at `field_idx`, and say whether it was seen
    /// before, or could not be held.
    pub fn observe(&mut self, field_idx: usize, key: &str) -> Seen {
        match self.seen.get_mut(&field_idx) {
            // contains-first keeps the clean-duplicate path allocation-free;
            // the owned String is built only for genuinely new keys.
            Some(set) if set.contains(key) => Seen::Again,
            Some(set) => {
                // Once spent, spent: a shorter value that would still fit is
                // not held either, so "not checked from row N" stays true.
                if self.spent.is_some() {
                    return Seen::Unheld;
                }
                let cost = PER_VALUE.saturating_add(key.len() as u64);
                let after = self.held.saturating_add(cost);
                if self.budget.is_some_and(|budget| after > budget) {
                    self.spent = Some(field_idx);
                    return Seen::Unheld;
                }
                self.held = after;
                set.insert(key.to_string());
                Seen::New
            }
            // Field isn't tracked (not unique) — treat as fresh.
            None => Seen::New,
        }
    }

    /// What the held values cost, in bytes, as the budget counts them.
    pub fn held_bytes(&self) -> u64 {
        self.held
    }

    /// The most the held values may cost, in bytes; `None` is no limit.
    pub fn budget(&self) -> Option<u64> {
        self.budget
    }

    /// The field (its index in the model) of the first value the budget left
    /// no room for; `None` while every value seen has been held.
    pub fn spent(&self) -> Option<usize> {
        self.spent
    }

    /// Whether the field at `field_idx` is uniqueness-tracked.
    pub fn tracks(&self, field_idx: usize) -> bool {
        self.seen.contains_key(&field_idx)
    }
}

#[cfg(test)]
mod tests {
    use super::{Seen, UniqueTracker};
    use crate::compile::CompiledContract;
    use crate::spec::Contract;

    fn contract() -> CompiledContract {
        let doc = Contract::parse(
            "covenant: 1\nid: t\nversion: 1.0.0\nmodels:\n  m:\n    fields:\n      \
             id: {type: string, unique: true}\n",
            "t.yaml",
        )
        .unwrap();
        CompiledContract::compile(&doc).unwrap()
    }

    /// `new` holds every value, as before: `gate` and embedders that never ask
    /// for a budget get no silent stop.
    #[test]
    fn new_has_no_budget() {
        let contract = contract();
        let tracker = UniqueTracker::new(contract.resolve_model(None).unwrap());
        assert_eq!(tracker.budget(), None);
    }

    /// Once a value does not fit, nothing more is held, not even a shorter one
    /// that would: "not checked from row N" stays true. A value held before
    /// is still caught when it repeats.
    #[test]
    fn once_spent_nothing_more_is_held_and_held_values_still_repeat() {
        let contract = contract();
        let model = contract.resolve_model(None).unwrap();
        let mut tracker = UniqueTracker::with_budget(model, Some(250));
        assert_eq!(tracker.observe(0, "a"), Seen::New); // 101 bytes
        assert_eq!(tracker.observe(0, &"x".repeat(200)), Seen::Unheld);
        assert_eq!(tracker.spent(), Some(0));
        assert_eq!(
            tracker.observe(0, "b"),
            Seen::Unheld,
            "it would fit, but spent is spent"
        );
        assert_eq!(tracker.observe(0, "a"), Seen::Again);
        assert_eq!(tracker.held_bytes(), 101);
    }
}
