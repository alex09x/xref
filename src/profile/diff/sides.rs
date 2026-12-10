/*
 * XRef — profile diff: checks that each recording matches the build given for its side
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

/// The image SHA-256 a profile was recorded against.
pub fn recorded_image(path: &std::path::Path) -> Result<String, Box<dyn std::error::Error>> {
    let mut input = std::io::BufReader::new(std::fs::File::open(path)?);
    let reader =
        super::super::codec::ProfileReader::new(&mut input).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(reader.header.image_sha256)
}

/// Checks that `before` was recorded against `-b` and `after` against `--other` (or `-b`), and
/// says which side is wrong, and whether the two builds are swapped.
pub fn check_sides(
    before: (&std::path::Path, &str),
    after: (&std::path::Path, &str),
    bin_sha: &str,
    other_sha: Option<&str>,
) -> Result<(), String> {
    let after_expected = other_sha.unwrap_or(bin_sha);
    if before.1 == bin_sha && after.1 == after_expected {
        return Ok(());
    }
    let hash = str::to_owned;
    if other_sha.is_some_and(|other| before.1 == other && after.1 == bin_sha) {
        return Err(format!(
            "the builds are swapped: {} was recorded against --other ({}) and {} against -b ({}); pass the before-build as -b and the after-build as --other",
            before.0.display(),
            hash(before.1),
            after.0.display(),
            hash(after.1)
        ));
    }
    let mut problems = Vec::new();
    if before.1 != bin_sha {
        problems.push(format!(
            "{} (before) was recorded against image {}, but -b is {}",
            before.0.display(),
            hash(before.1),
            hash(bin_sha)
        ));
    }
    if after.1 != after_expected {
        let flag = if other_sha.is_some() { "--other" } else { "-b (pass the after-build as --other)" };
        problems.push(format!(
            "{} (after) was recorded against image {}, but {flag} is {}",
            after.0.display(),
            hash(after.1),
            hash(after_expected)
        ));
    }
    Err(format!(
        "{}; -b is the build of the before profile, --other the build of the after profile",
        problems.join("; ")
    ))
}

#[cfg(test)]
mod tests {
    use super::check_sides;
    use std::path::Path;

    #[test]
    fn sha_mismatch_names_the_side_and_detects_swapped_builds() {
        let (b, a) = (Path::new("before.xprof"), Path::new("after.xprof"));
        assert!(check_sides((b, "aa"), (a, "bb"), "aa", Some("bb")).is_ok());
        let error = |result: Result<(), String>| result.err().unwrap_or_default();
        let swapped = error(check_sides((b, "bb"), (a, "aa"), "aa", Some("bb")));
        assert!(swapped.contains("swapped") && swapped.contains("before-build as -b"), "{swapped}");
        let wrong = error(check_sides((b, "cc"), (a, "bb"), "aa", Some("bb")));
        assert!(wrong.contains("before.xprof (before)") && !wrong.contains("after.xprof (after)"), "{wrong}");
        let no_other = error(check_sides((b, "aa"), (a, "bb"), "aa", None));
        assert!(no_other.contains("--other"), "{no_other}");
    }
}
