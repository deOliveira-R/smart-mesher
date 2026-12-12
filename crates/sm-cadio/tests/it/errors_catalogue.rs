//! `ERRORS.md` lists every `step.*` code the sources can raise.

use std::collections::BTreeSet;
use std::path::Path;

fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).expect("dir") {
        let p = e.expect("entry").path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn every_step_code_is_catalogued() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let md = std::fs::read_to_string(root.join("ERRORS.md")).expect("ERRORS.md");
    let mut files = Vec::new();
    rs_files(&root.join("src"), &mut files);
    let mut codes = BTreeSet::new();
    for f in files {
        let text = std::fs::read_to_string(&f).expect("source");
        for part in text.split("\"step.").skip(1) {
            let code: String = part.chars().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_').collect();
            if !code.is_empty() {
                codes.insert(code);
            }
        }
    }
    assert!(codes.len() >= 30, "found only {codes:?}");
    for c in codes {
        assert!(md.contains(&format!("`step.{c}`")), "ERRORS.md lacks step.{c}");
    }
}
