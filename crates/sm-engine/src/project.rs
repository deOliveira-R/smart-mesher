//! `project.toml`: format version, units, default tolerances and metadata.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};

/// Highest `project.toml` format version this build reads and the one it writes.
pub const FORMAT_VERSION: u32 = 1;

/// Default model tolerances recorded with the project.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tolerances {
    /// Linear tolerance in project units.
    pub linear: f64,
    /// Angular tolerance in radians.
    pub angular: f64,
}

/// What the project keeps of how it was worked on (`history` in `project.toml`, ruling F13).
///
/// Usually only the outcome matters, so recording the process is a deliberate choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum History {
    /// The default: the timeline (ops and branches) is the project; nothing else is written.
    /// Undo, redo and checkouts live only in the gitignored `.cache/` reflog.
    #[default]
    Path,
    /// Also keep the process: every apply, undo, redo, checkout, branch and reset is appended to
    /// the durable journal under `timeline/journal/`, committed with the project.
    Process,
}

impl History {
    /// The `project.toml` spelling: `path` or `process`.
    pub fn name(self) -> &'static str {
        match self {
            History::Path => "path",
            History::Process => "process",
        }
    }

    /// Parse `path` or `process`.
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "path" => Some(History::Path),
            "process" => Some(History::Process),
            _ => None,
        }
    }

    fn is_path(&self) -> bool {
        *self == History::Path
    }
}

/// What makes a mesh valid for `mesh.validate` when the call names no criterion (`validity` in
/// `project.toml`, ruling F24). The spellings are those of `sm_diag::ValidityCriterion`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Validity {
    /// The default: every face planar within the tolerance.
    #[default]
    Flat,
    /// A warped quad of wedge cells is information, the cell is judged by the fan checks and
    /// the Jacobian sign instead.
    Sound,
}

impl Validity {
    /// The `project.toml` spelling: `flat` or `sound`.
    pub fn name(self) -> &'static str {
        match self {
            Validity::Flat => "flat",
            Validity::Sound => "sound",
        }
    }

    /// Parse `flat` or `sound`.
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "flat" => Some(Validity::Flat),
            "sound" => Some(Validity::Sound),
            _ => None,
        }
    }

    fn is_flat(&self) -> bool {
        *self == Validity::Flat
    }
}

/// Contents of `project.toml`.
///
/// Unknown keys written by a newer minor version are kept in [`extra`](Self::extra) and written
/// back, so an older tool never silently drops them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectConfig {
    /// Format version (see [`FORMAT_VERSION`]).
    pub format: u32,
    /// Project name.
    pub name: String,
    /// Free-text description (no control characters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Length unit of the model, e.g. `"cm"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<String>,
    /// What is kept of the process (default [`History::Path`]; omitted from the file then, so a
    /// project made before the setting existed is written back byte for byte).
    #[serde(default, skip_serializing_if = "History::is_path")]
    pub history: History,
    /// The validity criterion `mesh.validate` uses without a `criterion` parameter (default
    /// [`Validity::Flat`]; omitted from the file then, like `history`).
    #[serde(default, skip_serializing_if = "Validity::is_flat")]
    pub validity: Validity,
    /// Default tolerances.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerances: Option<Tolerances>,
    /// Free-form string metadata, key-sorted.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
    /// Keys this build does not know.
    #[serde(flatten)]
    pub extra: BTreeMap<String, toml::Value>,
}

impl ProjectConfig {
    /// A config with the current format version and the given name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format: FORMAT_VERSION,
            name: name.into(),
            description: None,
            units: None,
            history: History::Path,
            validity: Validity::Flat,
            tolerances: None,
            metadata: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }

    /// Check the values that must survive a text round trip and CRLF checkouts: no control
    /// characters in strings, finite positive tolerances.
    pub fn validate(&self) -> Result<()> {
        let plain = |what: &str, s: &str| {
            if s.chars().any(char::is_control) { Err(EngineError::Format(format!("{what} contains a control character"))) } else { Ok(()) }
        };
        plain("name", &self.name)?;
        if let Some(d) = &self.description {
            plain("description", d)?;
        }
        if let Some(u) = &self.units {
            plain("units", u)?;
        }
        for (k, v) in &self.metadata {
            plain("metadata key", k)?;
            plain("metadata value", v)?;
        }
        if let Some(t) = &self.tolerances
            && !(t.linear.is_finite() && t.linear > 0.0 && t.angular.is_finite() && t.angular > 0.0)
        {
            return Err(EngineError::Format("tolerances must be finite and positive".into()));
        }
        Ok(())
    }

    /// Render as TOML text.
    pub fn to_toml(&self) -> Result<String> {
        self.validate()?;
        toml::to_string(self).map_err(|e| EngineError::Format(format!("project.toml: {e}")))
    }

    /// Parse TOML text, rejecting formats newer than [`FORMAT_VERSION`].
    pub fn from_toml(text: &str) -> Result<Self> {
        let cfg: ProjectConfig = toml::from_str(text).map_err(|e| EngineError::Format(format!("project.toml: {e}")))?;
        if cfg.format > FORMAT_VERSION {
            return Err(EngineError::UnsupportedFormat { found: cfg.format, supported: FORMAT_VERSION });
        }
        cfg.validate()?;
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_is_stable_text() {
        let mut c = ProjectConfig::new("reactor");
        c.units = Some("cm".into());
        c.tolerances = Some(Tolerances { linear: 1e-7, angular: 1e-9 });
        c.metadata.insert("b".into(), "2".into());
        c.metadata.insert("a".into(), "1".into());
        let t = c.to_toml().unwrap();
        assert_eq!(ProjectConfig::from_toml(&t).unwrap(), c);
        assert_eq!(ProjectConfig::from_toml(&t).unwrap().to_toml().unwrap(), t);
        assert!(t.find("a = ").unwrap() < t.find("b = ").unwrap(), "metadata is key-sorted");
    }

    #[test]
    fn history_defaults_to_path_and_is_omitted() {
        let c = ProjectConfig::from_toml("format = 1\nname = \"n\"\n").unwrap();
        assert_eq!(c.history, History::Path);
        assert_eq!(c.to_toml().unwrap(), "format = 1\nname = \"n\"\n");
        let mut p = ProjectConfig::new("n");
        p.history = History::Process;
        let t = p.to_toml().unwrap();
        assert!(t.contains("history = \"process\""), "{t}");
        assert_eq!(ProjectConfig::from_toml(&t).unwrap(), p);
        assert!(ProjectConfig::from_toml("format = 1\nname = \"n\"\nhistory = \"both\"\n").is_err());
    }

    #[test]
    fn validity_defaults_to_flat_and_is_omitted() {
        let c = ProjectConfig::from_toml("format = 1\nname = \"n\"\n").unwrap();
        assert_eq!(c.validity, Validity::Flat);
        assert_eq!(c.to_toml().unwrap(), "format = 1\nname = \"n\"\n");
        let mut p = ProjectConfig::new("n");
        p.validity = Validity::Sound;
        let t = p.to_toml().unwrap();
        assert!(t.contains("validity = \"sound\""), "{t}");
        assert_eq!(ProjectConfig::from_toml(&t).unwrap(), p);
        assert!(ProjectConfig::from_toml("format = 1\nname = \"n\"\nvalidity = \"strict\"\n").is_err());
    }

    #[test]
    fn rejects_bad_values() {
        let mut c = ProjectConfig::new("x");
        c.tolerances = Some(Tolerances { linear: f64::NAN, angular: 1.0 });
        assert!(c.to_toml().is_err());
        c.tolerances = Some(Tolerances { linear: 0.0, angular: 1.0 });
        assert!(c.validate().is_err());
        assert!(ProjectConfig::from_toml("name = 3").is_err());
        assert!(matches!(
            ProjectConfig::from_toml("format = 2\nname = \"n\""),
            Err(EngineError::UnsupportedFormat { found: 2, supported: 1 })
        ));
    }
}
