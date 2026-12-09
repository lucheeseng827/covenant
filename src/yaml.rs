//! YAML in and out: contracts, consumer manifests and conformance vectors.
//!
//! Read as YAML 1.2's core schema, which is what the contracts written for
//! the reader before this one (serde_yaml) meant. `yes`, `no`, `on`, `off`
//! and `y` stay text, as do `010` and `1_000`, and so does every value an
//! `allowed:` list is compared with. `.inf` and `.nan` read as the floats
//! they name.
//!
//! Two documents read differently from before, both on purpose:
//! - A key given twice in one mapping is an error. Before, the last silently
//!   won, so a field defined twice lost its first definition.
//! - A merge key (`<<: *base`) merges. Before, it read as a key named `<<`.
//!
//! A contract is small, and what reading one may hold is bounded: the
//! reader's limits on depth, nodes (250,000) and events stand, and those on
//! what anchors keep and what aliases expand to are tighter (see `options`).
//! An alias bomb is refused before it holds more than a few MiB.

use serde::de::DeserializeOwned;
use serde::Serialize;

/// A YAML document that does not read, said in one line: where, and what is
/// wrong. No source snippet: an error lands in JSON answers and CI logs too.
#[derive(Debug)]
pub(crate) struct Error(serde_saphyr::Error);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let options = serde_saphyr::render_options! {
            formatter: &serde_saphyr::UserMessageFormatter,
            snippets: serde_saphyr::SnippetMode::Off,
        };
        f.write_str(&self.0.render_with_options(options))
    }
}

/// Parse `text` into `T`, by YAML 1.2's core schema.
pub(crate) fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    serde_saphyr::from_str_with_options(text, options()).map_err(Error)
}

/// Parse `text` into `T` as [`from_str`] does, except that a key given twice
/// keeps its last value. Only for telling what kind of document `text` is:
/// the reader that then reads it in full refuses the duplicate, and says so.
pub(crate) fn probe<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    let mut options = options();
    options.duplicate_keys = serde_saphyr::DuplicateKeyPolicy::LastWins;
    serde_saphyr::from_str_with_options(text, options).map_err(Error)
}

/// Render `value` as YAML.
pub(crate) fn to_string<T: Serialize>(value: &T) -> Result<String, serde_saphyr::SerializeError> {
    serde_saphyr::to_string(value)
}

/// The events of anchored values the reader keeps, to replay at their aliases. Each is a copy of
/// about 180 bytes; the reader's default, a million, let a contract of under a kilobyte, anchors
/// nested ten deep, hold 64 MiB before it was refused.
const RECORDED_EVENTS: usize = 10_000;

/// The text of anchored values the reader keeps: 1 MiB.
const RECORDED_BYTES: usize = 1024 * 1024;

/// The text a document may hold once its aliases are expanded: 8 MiB.
const SCALAR_BYTES: usize = 8 * 1024 * 1024;

fn options() -> serde_saphyr::Options {
    let mut budget = serde_saphyr::Budget::default();
    budget.max_recorded_anchor_events = RECORDED_EVENTS;
    budget.max_recorded_anchor_bytes = RECORDED_BYTES;
    budget.max_total_scalar_bytes = SCALAR_BYTES;
    // What expanding aliases builds is bounded by the nodes (250,000) and the text above, so the
    // ratio of aliases to anchors is not checked: it refused a contract that uses one anchor in
    // each of more than a hundred fields (`f: *text`).
    budget.enforce_alias_anchor_ratio = false;
    // No `!include`: a contract reads no other file.
    budget.max_inclusion_depth = 0;

    let mut options = serde_saphyr::Options::default();
    options.budget = Some(budget);
    options.strict_booleans = true;
    options.leading_zero_numbers_as_strings = true;
    options.underscored_numbers_as_strings = true;
    options.non_finite_float_policy = serde_saphyr::NonFiniteFloatPolicy::PassThrough;
    options.duplicate_keys = serde_saphyr::DuplicateKeyPolicy::Error;
    options.merge_keys = serde_saphyr::MergeKeyPolicy::Merge;
    options
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    fn read(text: &str) -> Value {
        super::from_str(text).unwrap_or_else(|e| panic!("{text:?}: {e}"))
    }

    /// What serde_yaml read, this reads: plain scalars by YAML 1.2's core
    /// schema, not 1.1's.
    #[test]
    fn plain_scalars_read_as_yaml_1_2_core() {
        for (text, value) in [
            ("v: yes", json!("yes")),
            ("v: no", json!("no")),
            ("v: on", json!("on")),
            ("v: off", json!("off")),
            ("v: y", json!("y")),
            ("v: True", json!(true)),
            ("v: FALSE", json!(false)),
            ("v: 010", json!("010")),
            ("v: 08", json!("08")),
            ("v: 1_000", json!("1_000")),
            ("v: 0x1F", json!(31)),
            ("v: 0o17", json!(15)),
            ("v: 0b101", json!(5)),
            ("v: 1e3", json!(1000.0)),
            ("v: 1.2", json!(1.2)),
            ("v: ~", Value::Null),
            ("v:", Value::Null),
            ("v: 2026-11-26", json!("2026-11-26")),
            ("v: '12'", json!("12")),
            ("v: [USD, yes, 010]", json!(["USD", "yes", "010"])),
        ] {
            assert_eq!(read(text), json!({ "v": value }), "{text}");
        }
    }

    /// The limits the module promises: an alias bomb (a billion "lol"s from
    /// a few hundred bytes) and a document nested past any contract's depth
    /// are refused rather than expanded. A reader that expanded the bomb
    /// would run out of memory before returning, so `is_err` is the check.
    #[test]
    fn an_alias_bomb_and_deep_nesting_are_refused() {
        let mut bomb = String::from("a: &a [lol, lol, lol, lol, lol, lol, lol, lol, lol]\n");
        let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
        for pair in names.windows(2) {
            let (prev, next) = (pair[0], pair[1]);
            let refs = vec![format!("*{prev}"); 9].join(", ");
            bomb.push_str(&format!("{next}: &{next} [{refs}]\n"));
        }
        assert!(
            super::from_str::<Value>(&bomb).is_err(),
            "an alias bomb read"
        );
        let deep = format!("v: {}1{}", "[".repeat(1000), "]".repeat(1000));
        assert!(super::from_str::<Value>(&deep).is_err(), "1000 levels read");
    }

    #[test]
    fn a_key_given_twice_is_refused_and_a_merge_key_merges() {
        let twice = super::from_str::<Value>("a: 1\na: 2\n")
            .unwrap_err()
            .to_string();
        assert!(
            twice.contains("duplicate") && twice.contains("line 2"),
            "{twice}"
        );
        assert!(!twice.contains('\n'), "one line: {twice}");
        assert_eq!(
            read("base: &b {x: 1}\nv:\n  <<: *b\n  y: 2\n")["v"],
            json!({ "x": 1, "y": 2 })
        );
    }
}
