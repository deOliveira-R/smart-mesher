//! W6-7 MESH item 1 on real decks: `mesh.plan` after `mesh.auto` answers the same text whether the
//! kept plan serves it or a fresh plan does. The committed `ref_pin_h2` always, the refcorpus
//! `openmc-mini-3x3` when present. The no-reuse leg runs in a child process (`SM_MESHER_REUSE=0`
//! is read when the config is made) that writes its answer to a file.

use crate::prism::{SIZING, imported, mini_deck, script};

use std::path::{Path, PathBuf};

const CHILD_ENV: &str = "SM_P1_CHILD";

fn pin_deck() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sm-csgio/tests/fixtures/openmc/ref_pin_h2")
}

/// The printed `mesh.plan` of all volumes after `mesh.auto(strategy)`, and the state hash.
fn answer(deck: &Path, strategy: &str) -> String {
    let mut s = imported(deck);
    let v = script(
        &mut s,
        &format!(
            "{SIZING}let au = mesh.auto(strategy: \"{strategy}\")\nlet pl = mesh.plan(targets: all volumes)\nprint \"plan\", pl\nprint \"hash\", session.hash()\n"
        ),
    );
    v["output"].as_str().unwrap_or_default().to_owned()
}

/// The child leg: with `SM_P1_CHILD=pin|mini:strategy:file`, write the answer; otherwise a no-op.
#[test]
fn child_answer() {
    let Ok(spec) = std::env::var(CHILD_ENV) else { return };
    let mut it = spec.splitn(3, ':');
    let (deck, strategy, file) = (it.next().expect("deck"), it.next().expect("strategy"), it.next().expect("file"));
    let d = if deck == "pin" { pin_deck() } else { mini_deck().expect("mini deck") };
    std::fs::write(file, answer(&d, strategy)).expect("write");
}

fn fresh_answer(deck: &str, strategy: &str) -> String {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p1-{deck}-{strategy}-{}.txt", std::process::id()));
    let st = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args(["--exact", "plan_p1_deck::child_answer", "--test-threads=1"])
        .env("SM_MESHER_REUSE", "0")
        .env(CHILD_ENV, format!("{deck}:{strategy}:{}", file.display()))
        .output()
        .expect("spawn");
    assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stdout));
    let t = std::fs::read_to_string(&file).expect("child output");
    let _ = std::fs::remove_file(&file);
    t
}

fn check(deck: &str, d: &Path) {
    if std::env::var_os("SM_MESHER_REUSE").is_some() || std::env::var_os(CHILD_ENV).is_some() {
        println!("SKIP: reuse is set in the environment");
        return;
    }
    for strategy in ["default", "prism"] {
        let kept = answer(d, strategy);
        let fresh = fresh_answer(deck, strategy);
        assert!(kept.contains("plan_hash"), "{deck} {strategy}: {}", &kept[..kept.len().min(300)]);
        assert_eq!(kept, fresh, "{deck} {strategy}: the plan answer is the same with and without the kept plan");
    }
}

#[test]
fn the_plan_answer_on_the_pin_deck_is_the_same_with_and_without_the_kept_plan() {
    check("pin", &pin_deck());
}

#[test]
fn the_plan_answer_on_the_mini_deck_is_the_same_with_and_without_the_kept_plan() {
    let Some(d) = mini_deck() else {
        println!("SKIP mini 3x3: openmc-mini-3x3 not found (set SM_REFCORPUS_DIR)");
        return;
    };
    check("mini", &d);
}
