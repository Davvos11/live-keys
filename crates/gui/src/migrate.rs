//! Saved files that survive updates: each JSON format the app writes carries a
//! `"version"`, and a format change appends a migration that upgrades the old
//! JSON to the new, the way a database migrates its schema. Reading runs the
//! migrations a file still needs, so the structs only ever describe the current
//! format (no serde aliases or compatibility fields); the file is written back
//! in the new format at its next save.
//!
//! A file without a version is version 1, the format each had when versions
//! were introduced.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Upgrades one version's JSON to the next, in place.
pub type Migration = fn(&mut Value) -> Result<()>;

/// One kind of saved file.
pub struct Format {
    /// For messages ("config", "slot preset", …).
    pub name: &'static str,
    /// `MIGRATIONS[i]` upgrades version `i + 1` to `i + 2`. Only ever appended to.
    pub migrations: &'static [Migration],
}

#[derive(Serialize)]
struct Versioned<'a, T> {
    version: usize,
    #[serde(flatten)]
    data: &'a T,
}

impl Format {
    /// The version files are written in.
    pub const fn version(&self) -> usize {
        self.migrations.len() + 1
    }

    /// Parses `text`, upgrading it first if it's an older version.
    pub fn read<T: DeserializeOwned>(&self, text: &str) -> Result<T> {
        let mut json: Value = serde_json::from_str(text).with_context(|| format!("not a {} file", self.name))?;
        let object = json.as_object_mut().with_context(|| format!("not a {} file", self.name))?;
        let version = match object.remove("version") {
            None => 1,
            Some(version) => version
                .as_u64()
                .and_then(|version| usize::try_from(version).ok())
                .filter(|version| *version >= 1)
                .with_context(|| format!("{} file: version {version} isn't a version", self.name))?,
        };
        if version > self.version() {
            bail!(
                "{} file version {version} is from a newer live-keys (this one reads up to {})",
                self.name,
                self.version()
            );
        }
        for (from, migrate) in self.migrations.iter().enumerate().skip(version - 1) {
            migrate(&mut json).with_context(|| format!("upgrading a {} file from version {}", self.name, from + 1))?;
        }
        if version < self.version() {
            log::info!("upgraded a {} file from version {version} to {}", self.name, self.version());
        }
        serde_json::from_value(json).with_context(|| format!("reading a {} file", self.name))
    }

    /// `data` as JSON in the current version.
    pub fn write<T: Serialize>(&self, data: &T) -> Result<String> {
        Ok(serde_json::to_string_pretty(&Versioned { version: self.version(), data })?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Serialize, serde::Deserialize)]
    struct Now {
        volume_db: f32,
    }

    /// Version 1 had a linear `gain`; version 2 has `volume_db`.
    fn gain_to_db(json: &mut Value) -> Result<()> {
        let object = json.as_object_mut().context("not an object")?;
        let gain = object.remove("gain").and_then(|gain| gain.as_f64()).context("no gain")?;
        object.insert("volume_db".into(), (20.0 * gain.log10()).into());
        Ok(())
    }

    const FORMAT: Format = Format { name: "test", migrations: &[gain_to_db] };

    #[test]
    fn upgrades_old_files_and_refuses_newer_ones() {
        // No version: version 1, migrated.
        assert_eq!(FORMAT.read::<Now>(r#"{ "gain": 1.0 }"#).unwrap(), Now { volume_db: 0.0 });
        // Current: as it is, and what `write` makes reads back.
        let text = FORMAT.write(&Now { volume_db: -6.0 }).unwrap();
        assert!(text.starts_with("{\n  \"version\": 2,"));
        assert_eq!(FORMAT.read::<Now>(&text).unwrap(), Now { volume_db: -6.0 });
        assert!(FORMAT.read::<Now>(r#"{ "version": 3, "volume_db": 0 }"#).is_err());
        assert!(FORMAT.read::<Now>(r#"{ "version": 0, "volume_db": 0 }"#).is_err());
    }
}
