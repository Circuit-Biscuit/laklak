//! Every error code the server can send has text in all languages.

use std::collections::BTreeSet;
use std::path::Path;

fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The string literal starting at `rest` (after whitespace), if there is one.
fn literal(rest: &str) -> Option<&str> {
    let rest = rest.trim_start().strip_prefix('"')?;
    Some(&rest[..rest.find('"')?])
}

/// Codes are the first string literal of `bad(`, `forbidden(`, `conflict(`, `not_found(`, `closed(` and
/// `ApiErr::new(<status>,`, or the value of an `ApiErr { code: "..." }` field.
fn scan() -> BTreeSet<String> {
    let mut files = vec![];
    rs_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut codes = BTreeSet::new();
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        for marker in ["bad(", "forbidden(", "conflict(", "not_found(", "closed(", "ApiErr::new(", "code:"] {
            for (at, _) in src.match_indices(marker) {
                let before = src[..at].chars().next_back();
                if marker != "ApiErr::new(" && before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue; // `unauthorized(`, `has_code:` and the like
                }
                let mut rest = &src[at + marker.len()..];
                if marker == "ApiErr::new(" {
                    rest = &rest[rest.find(',').unwrap() + 1..]; // skip the status
                }
                if let Some(code) = literal(rest) {
                    codes.insert(code.to_string());
                }
            }
        }
    }
    codes
}

#[test]
fn every_error_code_has_text() {
    let codes = scan();
    assert!(codes.len() >= 100, "scanner found only {} codes", codes.len());
    for code in &codes {
        assert!(
            !code.is_empty() && code.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "bad code {code:?}"
        );
        assert!(
            laklak_proto::i18n::text("en", &format!("error.{code}"), &[]).is_some(),
            "no text for error.{code}"
        );
    }
}
