//! `docker-check` against a fake `docker` shim: the cause of a failed build reaches the message,
//! and the shared image tags are never built over or passed to `docker tag`.

#![cfg(unix)]

use sm_rt_bench::docker::{IMAGES, ImageStatus, Platform, build_failure, check_tag, docker_check_with};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const SHARED: [&str; 2] = ["smrt-bench-dagmc-moab", "smrt-bench-dagmc-dd"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn a_failed_build_reports_its_two_cause_lines_and_never_touches_the_shared_tags() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("smrt-bench-shim-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("calls.log");
    let shim = dir.join("docker");
    // `version` succeeds; `build` prints a dashboard pointer after two cause lines and fails.
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\ncase \"$1\" in\n  version) echo 29.0.0;;\n  build) echo 'fatal: cannot open include file' >&2; echo 'make: *** [all] failed with status 2' >&2; echo 'View build details: docker-desktop://x' >&2; exit 1;;\n  *) exit 1;;\nesac\n",
        log.display()
    );
    std::fs::write(&shim, script).unwrap();
    std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();

    let out = docker_check_with(&root(), shim.as_os_str()).unwrap();
    assert_eq!(out.len(), IMAGES.len());
    for (name, st) in &out {
        let ImageStatus::Failed(m) = st else { panic!("{name}: {st:?}") };
        assert!(m.contains("fatal: cannot open include file") && m.contains("make: *** [all] failed with status 2"), "{m}");
        assert!(!m.contains("View build details"), "{m}");
    }

    // Every call: no `tag`, and no build wrote a shared tag name.
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.lines().any(|l| l.starts_with("build ")), "{calls}");
    let host = Platform::host().unwrap();
    for l in calls.lines() {
        assert!(!l.starts_with("tag ") && !l.starts_with("image tag "), "{l}");
        let words: Vec<&str> = l.split_whitespace().collect();
        for s in SHARED {
            assert!(!words.contains(&s), "{s} passed to docker: {l}");
        }
        if words[0] == "build" {
            let t = words.iter().position(|w| *w == "-t").map(|i| words[i + 1]).unwrap();
            assert!(t.starts_with("smrt-bench-check/"), "{l}");
        }
    }
    assert_eq!(check_tag("smrt-bench-dagmc-dd", host), format!("smrt-bench-check/dagmc-dd:{}", host.conda));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn build_failure_takes_the_last_two_error_lines_else_the_last_two_lines() {
    assert_eq!(build_failure("a\nerror: one\nb\nError: two\nerror: three\nView build details: x\n"), "Error: two | error: three");
    assert_eq!(build_failure("one\ntwo\nthree\nView build details: x\n"), "two | three");
    assert_eq!(build_failure(""), "");
}
