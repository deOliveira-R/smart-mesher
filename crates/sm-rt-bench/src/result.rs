//! Result schema `smbench-result v1`, the environment record and the never-overwrite writer.
//!
//! A result file holds one row per `(tracker, workload, threads)` of one case. `result_hash` is a
//! SHA-256 over the non-timing fields only, so two runs can be compared by one string.

use crate::compare::Agreement;
use crate::error::{BenchError, Result};
use crate::rng::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Schema tag.
pub const SCHEMA: &str = "smbench-result v1";

/// Median, minimum and maximum of the timed repetitions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stat {
    /// Median.
    pub median: f64,
    /// Minimum.
    pub min: f64,
    /// Maximum.
    pub max: f64,
    /// Number of repetitions.
    pub reps: usize,
}

impl Stat {
    /// Statistics of `v` (empty gives zeros).
    pub fn of(v: &[f64]) -> Self {
        if v.is_empty() {
            return Self::default();
        }
        let mut s = v.to_vec();
        s.sort_by(f64::total_cmp);
        let n = s.len();
        let median = if n % 2 == 1 { s[n / 2] } else { 0.5 * (s[n / 2 - 1] + s[n / 2]) };
        Self { median, min: s[0], max: s[n - 1], reps: n }
    }
}

/// Determinism record of a row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Determinism {
    /// Hash of the outputs ordered by ray index.
    pub hash: String,
    /// Whether the hash was equal across thread counts and repetitions (`None` when not observed).
    /// Asserted for sm-rt, recorded as observed for competitors.
    pub stable: Option<bool>,
}

/// Geometry fidelity against the analytic reference (`geom_error`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GeomError {
    /// Largest absolute chord error.
    pub max_chord_err: f64,
    /// Mean absolute chord error.
    pub mean_chord_err: f64,
    /// Tracks with a different region sequence, per `1e5` tracks.
    pub sequence_failures_per_1e5: f64,
    /// Tracks compared (0 when the case has no analytic truth).
    pub tracks: usize,
}

/// Summary of an agreement check as stored in a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgreementSummary {
    /// Tracks checked.
    pub checked: usize,
    /// Tracks that disagree.
    pub failed: usize,
    /// Chords dropped as grazing.
    pub grazing: usize,
}

impl From<&Agreement> for AgreementSummary {
    fn from(a: &Agreement) -> Self {
        Self { checked: a.checked, failed: a.failed, grazing: a.grazing }
    }
}

/// One row: a tracker in a mode on a workload with a thread count.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    /// Tracker name.
    pub tracker: String,
    /// Mode (`surface`, `delta`, `block`, `walk`, ...).
    pub mode: String,
    /// Workload name.
    pub workload: String,
    /// Geometry the tracker traced (`exact`, `facets`, `tets`, `shared-tets`, `polyhedra`); empty
    /// for competitor rows, which hold the facets (or the shared mesh) by construction. Not in the
    /// result hash.
    pub geometry: String,
    /// Threads.
    pub threads: usize,
    /// Precision of the traversal.
    pub precision: String,
    /// Rays (or histories) per second.
    pub rays_per_s: Stat,
    /// Segments per track (W-track).
    pub segments_per_track: f64,
    /// Nanoseconds per segment (derived from the same run).
    pub ns_per_segment: f64,
    /// Steps per history (W-flight, surface mode: one fire per flight).
    pub fires_per_history: f64,
    /// Build seconds (`load_s + tree_s`).
    pub build_s: f64,
    /// Load seconds.
    pub load_s: f64,
    /// Tree build seconds.
    pub tree_s: f64,
    /// Structure bytes as the tracker reports them (competitors: peak RSS minus empty-model RSS).
    pub structure_bytes: u64,
    /// Peak resident set size, bytes (0 when not measured).
    pub peak_rss_bytes: u64,
    /// Lost rays or histories.
    pub lost: u64,
    /// Geometry fidelity.
    pub geom_error: GeomError,
    /// Agreement with the reference.
    pub agreement: AgreementSummary,
    /// Determinism.
    pub determinism: Determinism,
    /// Work counters as recorded by the adapter.
    pub counters: crate::adapter::Counters,
}

/// The machine and moment of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Env {
    /// CPU model string.
    pub cpu_model: String,
    /// Frequency governor (`n/a` off Linux).
    pub governor: String,
    /// Logical CPUs.
    pub ncpu: usize,
    /// Operating system.
    pub os: String,
    /// Architecture.
    pub arch: String,
    /// UTC time, `YYYY-MM-DDTHH:MM:SSZ`.
    pub date_utc: String,
    /// Hash of cpu model, ncpu, os and arch (no host names).
    pub machine_id: String,
    /// Virtualisation: `none` on bare metal, the hypervisor name in a VM, `n/a` off Linux,
    /// `unknown` (or empty, for files written before this field) when it was not detected.
    #[serde(default)]
    pub virt: String,
    /// Where `virt` came from: `systemd-detect-virt`, `cpuinfo` (the `hypervisor` flag of
    /// `/proc/cpuinfo`: a VM that hides the flag reads as `none` there), `n/a` or empty (not
    /// detected, or a file written before this field).
    #[serde(default)]
    pub virt_source: String,
}

impl Env {
    /// Detect the current machine.
    pub fn detect() -> Self {
        let os = std::env::consts::OS.to_string();
        let arch = std::env::consts::ARCH.to_string();
        let ncpu = std::thread::available_parallelism().map_or(1, usize::from);
        let cpu_model = cpu_model(&os);
        let governor = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
            .map_or_else(|_| "n/a".to_string(), |s| s.trim().to_string());
        let machine_id = sha256_hex(format!("{cpu_model}|{ncpu}|{os}|{arch}").as_bytes())[..16].to_string();
        let (virt, virt_source) = detect_virt(&os);
        Self { cpu_model, governor, ncpu, os, arch, date_utc: utc_now(), machine_id, virt, virt_source }
    }

    /// Why this is not a publishable machine; empty means bare-metal Linux x86_64 with the
    /// `performance` governor (ruling Q9, plan D6). Anything not proven is a reason.
    pub fn smoke_reasons(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.os != "linux" || self.arch != "x86_64" {
            v.push(format!("{}-{} is not Linux x86_64", self.os, self.arch));
        }
        if self.os == "linux" {
            match self.virt.as_str() {
                "none" => {}
                "" | "unknown" => v.push("bare metal not confirmed (virtualisation not detected)".to_string()),
                x => v.push(format!("virtual machine ({x})")),
            }
            if self.governor != "performance" {
                v.push(format!("governor is {}, not performance", self.governor));
            }
        }
        v
    }

    /// True unless this is bare-metal Linux x86_64 with the `performance` governor: such
    /// results are smoke results only (ruling Q9).
    pub fn smoke(&self) -> bool {
        !self.smoke_reasons().is_empty()
    }

    /// The UTC day, `YYYY-MM-DD`.
    pub fn day(&self) -> &str {
        self.date_utc.get(..10).unwrap_or(&self.date_utc)
    }
}

/// Virtualisation field from `systemd-detect-virt --vm` output (it prints `none` yet exits
/// non-zero on bare metal) with `/proc/cpuinfo` as the fallback (`hypervisor` flag).
pub fn virt_from(detect_out: Option<&str>, cpuinfo: Option<&str>) -> String {
    if let Some(o) = detect_out.map(str::trim).filter(|o| !o.is_empty() && !o.contains(char::is_whitespace)) {
        return o.to_string();
    }
    match cpuinfo {
        Some(t) if t.lines().any(|l| l.starts_with("flags") && l.split_whitespace().any(|w| w == "hypervisor")) => "hypervisor".to_string(),
        Some(t) if t.lines().any(|l| l.starts_with("flags")) => "none".to_string(),
        _ => "unknown".to_string(),
    }
}

/// Where [`virt_from`] took its answer: `systemd-detect-virt`, `cpuinfo`, or empty when neither
/// gave one.
pub fn virt_source_of(detect_out: Option<&str>, cpuinfo: Option<&str>) -> &'static str {
    if detect_out.map(str::trim).is_some_and(|o| !o.is_empty() && !o.contains(char::is_whitespace)) {
        "systemd-detect-virt"
    } else if cpuinfo.is_some_and(|t| t.lines().any(|l| l.starts_with("flags"))) {
        "cpuinfo"
    } else {
        ""
    }
}

fn detect_virt(os: &str) -> (String, String) {
    if os != "linux" {
        return ("n/a".to_string(), "n/a".to_string());
    }
    let out = std::process::Command::new("systemd-detect-virt")
        .arg("--vm")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").ok();
    (virt_from(out.as_deref(), cpuinfo.as_deref()), virt_source_of(out.as_deref(), cpuinfo.as_deref()).to_string())
}

/// SMT state from `/sys/devices/system/cpu/smt/control` (`on`, `off`, ...); `n/a` when absent.
pub fn smt_from(control: Option<&str>) -> String {
    control.map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| "n/a".to_string(), str::to_string)
}

fn run_text(prog: &str, args: &[&str]) -> String {
    std::process::Command::new(prog)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn cpu_model(os: &str) -> String {
    let cmd = |prog: &str, args: &[&str]| {
        std::process::Command::new(prog)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let found = match os {
        "macos" => cmd("sysctl", &["-n", "machdep.cpu.brand_string"]),
        "linux" => std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| {
            t.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_string())
        }),
        _ => None,
    };
    found.filter(|s| !s.is_empty()).unwrap_or_else(|| "unknown".to_string())
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ` (civil-from-days, no calendar dependency).
pub fn utc_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    utc_from_secs(secs)
}

/// Format Unix seconds as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_from_secs(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// One result file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResultFile {
    /// `smbench-result v1`.
    pub schema: String,
    /// Case name.
    pub case: String,
    /// Scale name of the case.
    pub scale: String,
    /// Tracker set (names joined with `+`).
    pub tracker_set: String,
    /// True for `--model` runs (never written under the repository).
    pub model_run: bool,
    /// Machine and date.
    pub env: Env,
    /// Source commit of the harness (empty when unknown).
    pub git_sha: String,
    /// Image id of the first competitor with an identity (empty for in-process trackers); kept
    /// for old readers, `images` has every competitor.
    pub image_digest: String,
    /// Identity of the image behind each competitor tracker (`dagmc-moab`, ...). Not part of
    /// `result_hash`: the platform differs between machines on purpose.
    #[serde(default)]
    pub images: BTreeMap<String, ImageIdentity>,
    /// Rows.
    pub rows: Vec<Row>,
    /// Rows that could not be produced, each with the failing command or reason (never hashed).
    #[serde(default)]
    pub partial: Vec<String>,
    /// Observations that are not rows, e.g. how two competitors compared (never hashed).
    #[serde(default)]
    pub notes: Vec<String>,
    /// SHA-256 over the non-timing fields of the rows.
    pub result_hash: String,
}

/// What identifies the image that produced the rows of a competitor. Read from the image after the
/// build (`docker image inspect` plus the files the Dockerfile records under `/bench`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageIdentity {
    /// `docker image inspect` `.Id`.
    pub image_id: String,
    /// First repo digest Docker lists (a local image's own `name@sha256:`), empty if none.
    pub repo_digest: String,
    /// Index digest of the base image (the pin in `docker/pins.env`).
    pub base_index_digest: String,
    /// `os/arch` of the image, e.g. `linux/arm64`.
    pub platform: String,
    /// Source commits built into the image, one entry per line of `/bench/source-commits.txt`.
    pub source_commits: Vec<String>,
    /// SHA-256 of the explicit conda lock of the image (empty when it has none).
    pub conda_lock_sha256: String,
    /// SHA-256 of `/bench/versions.txt` (conda export or `dpkg-query -W`).
    pub versions_sha256: String,
    /// MOAB version from `/bench/versions.txt` (empty when not listed).
    pub moab_version: String,
}

/// The Docker Desktop VM as the container sees it. On macOS the container's CPU count, memory
/// and kernel are the VM's, not the host's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockerVm {
    /// `docker info` `NCPU`.
    pub ncpu: usize,
    /// `docker info` `MemTotal`, bytes.
    pub mem_total_bytes: u64,
    /// `docker info` `KernelVersion`.
    pub kernel: String,
    /// `docker version` server version.
    pub server_version: String,
    /// `docker info` `OperatingSystem`.
    pub operating_system: String,
    /// First CPU model line of the container's `/proc/cpuinfo` (or a note when there is none).
    pub container_cpu: String,
}

/// The non-timing view of a row that `result_hash` covers.
#[derive(Serialize)]
struct StableRow<'a> {
    tracker: &'a str,
    mode: &'a str,
    workload: &'a str,
    threads: usize,
    precision: &'a str,
    segments_per_track: f64,
    fires_per_history: f64,
    lost: u64,
    geom_error: &'a GeomError,
    agreement: &'a AgreementSummary,
    determinism_hash: &'a str,
    counters: &'a crate::adapter::Counters,
}

impl ResultFile {
    /// A file with the schema tag set and no rows.
    pub fn new(case: &str, scale: &str, env: Env) -> Self {
        Self { schema: SCHEMA.to_string(), case: case.into(), scale: scale.into(), env, ..Self::default() }
    }

    /// Hash over case, scale and the non-timing fields of every row.
    pub fn compute_hash(&self) -> Result<String> {
        let stable: Vec<StableRow<'_>> = self
            .rows
            .iter()
            .map(|r| StableRow {
                tracker: &r.tracker,
                mode: &r.mode,
                workload: &r.workload,
                threads: r.threads,
                precision: &r.precision,
                segments_per_track: r.segments_per_track,
                fires_per_history: r.fires_per_history,
                lost: r.lost,
                geom_error: &r.geom_error,
                agreement: &r.agreement,
                determinism_hash: &r.determinism.hash,
                counters: &r.counters,
            })
            .collect();
        let body = serde_json::to_vec(&(&self.case, &self.scale, stable))?;
        Ok(sha256_hex(&body))
    }

    /// Set `result_hash` from the rows and the tracker set from their names.
    pub fn seal(&mut self) -> Result<()> {
        let mut names: Vec<&str> = self.rows.iter().map(|r| r.tracker.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        self.tracker_set = names.join("+");
        self.result_hash = self.compute_hash()?;
        Ok(())
    }

    /// Parse a result file.
    pub fn from_json(text: &str) -> Result<Self> {
        let f: Self = serde_json::from_str(text)?;
        if f.schema != SCHEMA {
            return Err(BenchError::Format { what: "smbench-result", why: format!("schema {:?}, expected {SCHEMA:?}", f.schema) });
        }
        Ok(f)
    }
}

/// True when `path` is inside a git work tree (`.git` as a directory or a file, as in worktrees,
/// in the nearest existing ancestor or any parent of it).
pub fn inside_repo(path: &Path) -> bool {
    let mut p = path.to_path_buf();
    while !p.exists() {
        if !p.pop() {
            return false;
        }
    }
    let Ok(real) = p.canonicalize() else { return true }; // cannot prove it is outside
    real.ancestors().any(|a| a.join(".git").exists())
}

/// Write `f` into `dir` as `<case>-<tracker_set>-<UTC>-<pid>-<n>.json` (`n` counts writes of this process), opened with `create_new`.
/// A `model_run` file is refused when `dir` is inside a git work tree: the model and everything
/// derived from it must not reach the repository.
pub fn write_result(dir: &Path, f: &ResultFile) -> Result<PathBuf> {
    if f.model_run && inside_repo(dir) {
        return Err(BenchError::Fairness(format!("--model results must not be written inside the repository ({})", dir.display())));
    }
    std::fs::create_dir_all(dir).map_err(|e| BenchError::io(dir, e))?;
    let stamp: String = f.env.date_utc.chars().filter(|c| c.is_ascii_digit() || *c == 'T' || *c == 'Z').collect();
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = format!(
        "{}-{}-{}-{}-{}.json",
        f.case,
        if f.tracker_set.is_empty() { "none" } else { &f.tracker_set },
        stamp,
        std::process::id(),
        seq
    );
    let path = dir.join(name);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| BenchError::io(&path, e))?;
    let mut text = serde_json::to_vec_pretty(f)?;
    text.push(b'\n');
    file.write_all(&text).map_err(|e| BenchError::io(&path, e))?;
    Ok(path)
}

/// Toolchain record written next to the results as `bench-env.json` (no host names).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchEnv {
    /// `rustc --version` output.
    pub rustc: String,
    /// Machine and moment.
    pub env: Env,
    /// The Docker VM, when Docker answered at the time of the run.
    #[serde(default)]
    pub docker: Option<DockerVm>,
    /// Kernel release (`uname -r`).
    #[serde(default)]
    pub kernel: String,
    /// `lscpu` output (Linux; empty elsewhere).
    #[serde(default)]
    pub lscpu: String,
    /// SMT state (`on`, `off`, `n/a`).
    #[serde(default)]
    pub smt: String,
    /// Isolated core list from the kernel (`/sys/devices/system/cpu/isolated`), empty when none.
    #[serde(default)]
    pub isolated_cores: String,
    /// Core list the run was pinned to (`--cpuset-cpus` and `taskset`), from `SMRT_BENCH_CORES`.
    #[serde(default)]
    pub cores: String,
}

impl BenchEnv {
    /// Detect the current environment.
    pub fn detect() -> Self {
        let rustc = std::process::Command::new("rustc")
            .arg("--version")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let read = |p: &str| std::fs::read_to_string(p).ok();
        Self {
            rustc,
            env: Env::detect(),
            docker: None,
            kernel: run_text("uname", &["-r"]),
            lscpu: run_text("lscpu", &[]),
            smt: smt_from(read("/sys/devices/system/cpu/smt/control").as_deref()),
            isolated_cores: read("/sys/devices/system/cpu/isolated").map(|s| s.trim().to_string()).unwrap_or_default(),
            cores: std::env::var("SMRT_BENCH_CORES").unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formatting_is_exact() {
        assert_eq!(utc_from_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_from_secs(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_from_secs(1_793_836_800 + 3661), "2026-11-05T01:01:01Z");
    }

    #[test]
    fn stat_of_odd_and_even() {
        let s = Stat::of(&[3.0, 1.0, 2.0]);
        assert_eq!((s.median, s.min, s.max, s.reps), (2.0, 1.0, 3.0, 3));
        assert_eq!(Stat::of(&[1.0, 2.0, 3.0, 4.0]).median, 2.5);
        assert_eq!(Stat::of(&[]).reps, 0);
    }

    #[test]
    fn hash_ignores_timing_and_env() {
        let mut a = ResultFile::new("P1", "tiny", Env::default());
        a.rows.push(Row { tracker: "stub".into(), workload: "w-track".into(), threads: 1, ..Row::default() });
        a.seal().unwrap();
        let mut b = a.clone();
        b.env.cpu_model = "other".into();
        b.env.date_utc = "2030-01-01T00:00:00Z".into();
        b.rows[0].rays_per_s = Stat { median: 9.0, min: 1.0, max: 10.0, reps: 7 };
        b.rows[0].build_s = 3.0;
        assert_eq!(b.compute_hash().unwrap(), a.result_hash);
        b.rows[0].lost = 1;
        assert_ne!(b.compute_hash().unwrap(), a.result_hash);
    }

    #[test]
    fn image_identity_round_trips_and_stays_out_of_the_result_hash() {
        let id = ImageIdentity {
            image_id: "sha256:abc".into(),
            repo_digest: String::new(),
            base_index_digest: "937d".into(),
            platform: "linux/arm64".into(),
            source_commits: vec!["double-down=437ad209eac5".into()],
            conda_lock_sha256: "aa".into(),
            versions_sha256: "bb".into(),
            moab_version: "5.6.0".into(),
        };
        let text = serde_json::to_string(&id).unwrap();
        assert_eq!(serde_json::from_str::<ImageIdentity>(&text).unwrap(), id);
        let mut a = ResultFile::new("P1", "tiny", Env::default());
        a.rows.push(Row { tracker: "dagmc-moab".into(), workload: "w-track".into(), threads: 1, ..Row::default() });
        a.seal().unwrap();
        let mut b = a.clone();
        b.images.insert("dagmc-moab".into(), id);
        b.image_digest = "sha256:abc".into();
        assert_eq!(b.compute_hash().unwrap(), a.result_hash);
        let back = ResultFile::from_json(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(back, b);
        // A file written before `images` existed still loads.
        let mut v: serde_json::Value = serde_json::to_value(&a).unwrap();
        v.as_object_mut().unwrap().remove("images");
        assert!(ResultFile::from_json(&v.to_string()).unwrap().images.is_empty());
    }

    #[test]
    fn bench_env_without_a_docker_block_still_loads() {
        let e = BenchEnv {
            rustc: "rustc 1".into(),
            env: Env::default(),
            docker: Some(DockerVm { ncpu: 10, ..DockerVm::default() }),
            kernel: "6.8.0".into(),
            lscpu: "Architecture: x86_64".into(),
            smt: "off".into(),
            isolated_cores: "2-7".into(),
            cores: "2-7".into(),
        };
        let text = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<BenchEnv>(&text).unwrap(), e);
        let mut v: serde_json::Value = serde_json::to_value(&e).unwrap();
        v.as_object_mut().unwrap().remove("docker");
        assert_eq!(serde_json::from_value::<BenchEnv>(v).unwrap().docker, None);
        // A record written before the x86_64 fields existed still loads, with them empty.
        let old = r#"{"rustc":"rustc 1","env":{"cpu_model":"c","governor":"g","ncpu":1,"os":"linux","arch":"x86_64","date_utc":"2026-11-05T00:00:00Z","machine_id":"m"}}"#;
        let b: BenchEnv = serde_json::from_str(old).unwrap();
        assert_eq!((b.kernel.as_str(), b.smt.as_str(), b.env.virt.as_str()), ("", "", ""));
        assert!(b.env.smoke(), "an unproven machine is a smoke machine");
    }

    fn fake(os: &str, arch: &str, virt: &str, governor: &str) -> Env {
        Env { os: os.into(), arch: arch.into(), virt: virt.into(), governor: governor.into(), ..Env::default() }
    }

    #[test]
    fn banner_decision_over_four_fake_environments() {
        assert!(fake("linux", "x86_64", "none", "performance").smoke_reasons().is_empty());
        assert!(!fake("linux", "x86_64", "none", "performance").smoke());
        let vm = fake("linux", "x86_64", "kvm", "performance");
        assert!(vm.smoke());
        assert_eq!(vm.smoke_reasons(), vec!["virtual machine (kvm)".to_string()]);
        let ps = fake("linux", "x86_64", "none", "powersave");
        assert_eq!(ps.smoke_reasons(), vec!["governor is powersave, not performance".to_string()]);
        let mac = fake("macos", "aarch64", "n/a", "n/a");
        assert_eq!(mac.smoke_reasons(), vec!["macos-aarch64 is not Linux x86_64".to_string()]);
        // Undetected virtualisation and Linux arm64 are not publishable either.
        assert!(fake("linux", "x86_64", "", "performance").smoke());
        assert!(fake("linux", "aarch64", "none", "performance").smoke());
    }

    #[test]
    fn virt_detection_parses_tool_output_and_cpuinfo() {
        assert_eq!(virt_from(Some("none\n"), None), "none");
        assert_eq!(virt_from(Some("kvm"), Some("flags : fpu")), "kvm");
        assert_eq!(virt_from(Some("Failed to run: no such file"), Some("flags\t: fpu hypervisor")), "hypervisor");
        assert_eq!(virt_from(None, Some("flags\t: fpu sse")), "none");
        assert_eq!(virt_from(None, None), "unknown");
        assert_eq!(virt_source_of(Some("none\n"), None), "systemd-detect-virt");
        assert_eq!(virt_source_of(Some("Failed to run: no such file"), Some("flags\t: fpu hypervisor")), "cpuinfo");
        assert_eq!(virt_source_of(None, Some("flags\t: fpu sse")), "cpuinfo");
        assert_eq!(virt_source_of(None, None), "");
        assert_eq!(smt_from(Some("on\n")), "on");
        assert_eq!(smt_from(None), "n/a");
    }

    #[test]
    fn json_round_trip() {
        let mut a = ResultFile::new("P1", "tiny", Env::detect());
        a.rows.push(Row { tracker: "stub".into(), ..Row::default() });
        a.seal().unwrap();
        let text = serde_json::to_string(&a).unwrap();
        assert_eq!(ResultFile::from_json(&text).unwrap(), a);
        assert!(ResultFile::from_json(&text.replace(SCHEMA, "smbench-result v0")).is_err());
    }
}
