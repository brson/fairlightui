//! Text snapshots of display lists.

use std::path::Path;

/// Set this in the environment to rewrite snapshots rather than compare.
pub const UPDATE_VAR: &str = "UPDATE_SNAPSHOTS";

/// Compare `actual` against `tests/snapshots/<name>.txt` in the calling crate.
///
/// Set `UPDATE_SNAPSHOTS=1` to write snapshots instead of comparing; a missing
/// snapshot is always written, so a new test starts by recording.
#[macro_export]
macro_rules! assert_snapshot {
    ($name:expr, $actual:expr $(,)?) => {
        $crate::snapshot::assert_snapshot_in(
            ::std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"),
            $name,
            $actual,
        )
    };
}

/// Compare `actual` against the stored snapshot named `name`, under `dir`.
///
/// Prefer the [`assert_snapshot!`] macro, which resolves `dir` to the calling
/// crate's `tests/snapshots`.
///
/// # Panics
///
/// Panics with a line diff when the snapshot does not match.
#[track_caller]
pub fn assert_snapshot_in(dir: impl AsRef<Path>, name: &str, actual: &str) {
    let path = dir.as_ref().join(format!("{name}.txt"));
    let updating = std::env::var(UPDATE_VAR).is_ok_and(|v| v != "0");

    if !path.exists() {
        write(&path, actual);
        eprintln!("recorded new snapshot {}", path.display());
        return;
    }

    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));

    if expected == actual {
        return;
    }

    if updating {
        write(&path, actual);
        eprintln!("updated snapshot {}", path.display());
        return;
    }

    let actual_path = path.with_extension("actual.txt");
    write(&actual_path, actual);
    panic!(
        "snapshot `{name}` does not match\n\
         {}\n\
         expected: {}\n\
         actual:   {}\n\
         re-run with {UPDATE_VAR}=1 to accept",
        diff(&expected, actual),
        path.display(),
        actual_path.display(),
    );
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .unwrap_or_else(|e| panic!("creating {}: {e}", parent.display()));
    }
    std::fs::write(path, contents).unwrap_or_else(|e| panic!("writing {}: {e}", path.display()));
}

/// A line-oriented diff, showing only changed regions with a little context.
fn diff(expected: &str, actual: &str) -> String {
    let e: Vec<&str> = expected.lines().collect();
    let a: Vec<&str> = actual.lines().collect();
    let mut out = String::new();
    let mut shown = 0usize;

    for i in 0..e.len().max(a.len()) {
        let el = e.get(i).copied();
        let al = a.get(i).copied();
        if el == al {
            continue;
        }
        if shown >= 20 {
            out.push_str("  ... (further differences suppressed)\n");
            break;
        }
        shown += 1;
        out.push_str(&format!("  line {}:\n", i + 1));
        match el {
            Some(l) => out.push_str(&format!("    - {l}\n")),
            None => out.push_str("    - (missing)\n"),
        }
        match al {
            Some(l) => out.push_str(&format!("    + {l}\n")),
            None => out.push_str("    + (missing)\n"),
        }
    }

    if shown == 0 {
        out.push_str("  (differs only in trailing whitespace)\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_reports_the_changed_line() {
        let d = diff("a\nb\nc\n", "a\nX\nc\n");
        assert!(d.contains("line 2"), "{d}");
        assert!(d.contains("- b"), "{d}");
        assert!(d.contains("+ X"), "{d}");
    }

    #[test]
    fn diff_reports_length_changes() {
        let d = diff("a\n", "a\nb\n");
        assert!(d.contains("- (missing)"), "{d}");
        assert!(d.contains("+ b"), "{d}");
    }

    #[test]
    fn identical_input_produces_no_lines() {
        let d = diff("a\nb\n", "a\nb\n");
        assert!(d.contains("trailing whitespace"), "{d}");
    }
}
