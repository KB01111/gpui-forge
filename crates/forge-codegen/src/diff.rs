//! Unified diff helpers for the "Generated Rust / Diff" viewer.

use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiffSummary {
    pub added: usize,
    pub removed: usize,
    pub changed: bool,
}

/// Render a unified diff between two versions of a source file.
pub fn unified_diff(old: &str, new: &str, context: usize) -> String {
    let diff = TextDiff::from_lines(old, new);
    diff.unified_diff()
        .context_radius(context.max(1))
        .header("before", "after")
        .to_string()
}

/// Counts of added/removed lines between two strings.
pub fn diff_summary(old: &str, new: &str) -> DiffSummary {
    if old == new {
        return DiffSummary::default();
    }
    let diff = TextDiff::from_lines(old, new);
    let mut added = 0;
    let mut removed = 0;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    DiffSummary {
        added,
        removed,
        changed: added > 0 || removed > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_diff_marks_added_and_removed_lines() {
        let old = "fn main() {\n    println!(\"old\");\n}\n";
        let new = "fn main() {\n    println!(\"new\");\n    println!(\"extra\");\n}\n";
        let diff = unified_diff(old, new, 3);
        assert!(diff.contains("--- before"));
        assert!(diff.contains("+++ after"));
        assert!(diff.contains("-    println!(\"old\");"));
        assert!(diff.contains("+    println!(\"new\");"));
        assert!(diff.contains("+    println!(\"extra\");"));
    }

    #[test]
    fn summary_counts_changes() {
        assert_eq!(diff_summary("a\n", "a\n"), DiffSummary { added: 0, removed: 0, changed: false });
        let summary = diff_summary("a\nb\n", "a\nc\nd\n");
        assert_eq!(summary.added, 2);
        assert_eq!(summary.removed, 1);
        assert!(summary.changed);
    }
}
