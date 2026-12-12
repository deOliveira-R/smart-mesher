//! `session.export(..., options: {regions: ...})` from a script over the real standard server: the MCP
//! `run_script` tool and the `session_export` tool write the same `.smsh` with the same region sets
//! on the W4 regions lattice (117 regions after the lattice/ring/sector split).
#![allow(missing_docs)]

use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sm_server::{Server, standard};

/// A scratch directory below the target tree, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-regions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("scratch dir");
        Scratch(d)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn call(server: &mut Server, name: &str, arguments: Value) -> Value {
    let msgs = [
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}}),
    ];
    let input: String = msgs.iter().map(|m| format!("{m}\n")).collect();
    let mut out = Vec::new();
    sm_mcp::run_stdio(server, Cursor::new(input.into_bytes()), &mut out).expect("run");
    let text = String::from_utf8(out).expect("utf8");
    let reply: Value = serde_json::from_str(text.lines().nth(1).expect("reply")).expect("json");
    reply["result"].clone()
}

/// The number of `region/` occurrences in a `.smsh` image.
fn region_sets(bytes: &[u8]) -> usize {
    bytes.windows(7).filter(|w| *w == b"region/").count()
}

#[test]
fn script_export_with_the_split_equals_the_mcp_export_tool() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let model = std::fs::read_to_string(repo.join("tools/w4_regions.smesh")).expect("w4_regions.smesh");
    let dir = Scratch::new();
    let via_script = dir.0.join("script.smsh");
    let via_tool = dir.0.join("tool.smsh");
    let split = json!({"regions": {"split": ["lattice", "ring", "sector"]}});
    let mut s = Server::new(standard()).expect("server");

    let text = format!(
        "{model}\nsession.export({}, options: {{regions: {{split: [\"lattice\", \"ring\", \"sector\"]}}}})\n",
        json!(via_script.to_string_lossy())
    );
    let r = call(&mut s, "run_script", json!({"text": text}));
    assert_eq!(r["isError"], false, "{r}");
    let r = call(&mut s, "session_export", json!({"path": via_tool.to_string_lossy(), "format": "smsh", "options": split}));
    assert_eq!(r["isError"], false, "{r}");

    let a = std::fs::read(&via_script).expect("script export");
    let b = std::fs::read(&via_tool).expect("tool export");
    assert_eq!(a, b, "the script and the tool write the same bytes");
    assert_eq!(region_sets(&a), 117, "the pinned region count of the w4_regions lattice");
}

#[test]
fn an_invalid_option_key_gives_the_tool_error_from_a_script() {
    let mut s = Server::new(standard()).expect("server");
    call(&mut s, "run_script", json!({"text": "model.create_brick(x: 1.0)\nmesh.run(targets: TopoVolume#1)\n"}));
    let tool = call(&mut s, "session_export", json!({"format": "smsh", "inline": true, "options": {"bogus": 1}}));
    assert_eq!(tool["isError"], true, "{tool}");
    let script = call(&mut s, "run_script", json!({"text": "session.export(\"x.smsh\", options: {bogus: 1})\n"}));
    assert_eq!(script["isError"], true, "{script}");
    let want = tool["structuredContent"]["error"]["message"].as_str().expect("tool message");
    let got = script["structuredContent"]["error"]["message"].as_str().expect("script message");
    assert!(want.contains("unknown `smsh` option `bogus`"), "{want}");
    assert!(got.contains(want), "script: {got}\ntool: {want}");
}
