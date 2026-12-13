//! A small blocking client for PackageKit's D-Bus API (`org.freedesktop.PackageKit`
//! on the system bus): one transaction at a time, followed through its signals.
//!
//! Every transaction is marked interactive (`SetHints(["interactive=true"])`):
//! without it, installs fail at once ("Failed to obtain authentication") instead
//! of polkit asking for the password in the desktop's own dialog.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::MatchRule;

use crate::Progress;

const SERVICE: &str = "org.freedesktop.PackageKit";
const PATH: &str = "/org/freedesktop/PackageKit";
const TRANSACTION: &str = "org.freedesktop.PackageKit.Transaction";

/// `Resolve`'s filter: none (`PK_FILTER_ENUM_NONE`).
const FILTER_NONE: u64 = 1;
/// `InstallPackages`' flags: only packages from trusted (signed) repositories.
const ONLY_TRUSTED: u64 = 1 << 1;
/// `Finished`'s exit values.
const EXIT_SUCCESS: u32 = 1;
const EXIT_CANCELLED: u32 = 3;
const EXIT_CANCELLED_PRIORITY: u32 = 9;
/// `Percentage` when it isn't known.
const PERCENTAGE_UNKNOWN: u32 = 101;

pub struct PackageKit {
    connection: Connection,
}

impl PackageKit {
    /// Connects to PackageKit on the system bus; `None` if it isn't there (no
    /// system bus, its name neither owned nor activatable) or doesn't answer
    /// (logged): installs then go another way.
    pub fn connect() -> Option<Self> {
        let connection = Connection::system().map_err(|err| log::warn!("no system D-Bus: {err}")).ok()?;
        let dbus = zbus::blocking::fdo::DBusProxy::new(&connection).map_err(|err| log::warn!("D-Bus: {err}")).ok()?;
        let name = zbus::names::BusName::try_from(SERVICE).expect("a valid bus name");
        let owned = dbus.name_has_owner(name).unwrap_or(false);
        let activatable = || dbus.list_activatable_names().is_ok_and(|names| names.iter().any(|name| name.as_str() == SERVICE));
        if !owned && !activatable() {
            log::info!("no PackageKit on the system bus");
            return None;
        }
        let packagekit = Self { connection };
        // Activates the service if it isn't running.
        match packagekit.distro_id() {
            Ok(_) => Some(packagekit),
            Err(err) => {
                log::warn!("PackageKit doesn't answer: {err:#}");
                None
            }
        }
    }

    /// `name;version;arch`, e.g. `ubuntu;26.04;x86_64`.
    pub fn distro_id(&self) -> Result<String> {
        let reply = self.connection.call_method(
            Some(SERVICE),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(SERVICE, "DistroId"),
        )?;
        let value: OwnedValue = reply.body().deserialize()?;
        Ok(String::try_from(value)?)
    }

    /// What the repositories (and the system) have of `names`: `(info, package
    /// id)`, info 1 installed, 2 available. Needs no password.
    pub fn resolve(&self, names: &[&str]) -> Result<Vec<(u32, String)>> {
        let mut packages = Vec::new();
        self.transaction(
            |tx| tx.call("Resolve", &(FILTER_NONE, names)),
            |info, id| packages.push((info, id)),
            &Progress::default(),
        )?;
        Ok(packages)
    }

    /// Installs package ids from the repositories (polkit asks for the password).
    pub fn install_packages(&self, ids: &[String], progress: &Progress) -> Result<()> {
        self.transaction(|tx| tx.call("InstallPackages", &(ONLY_TRUSTED, ids)), |_, _| {}, progress)
    }

    /// Installs a package file, pulling its dependencies from the repositories
    /// (polkit asks for the password, every time).
    pub fn install_file(&self, file: &Path, progress: &Progress) -> Result<()> {
        let file = file.to_str().context("a package path that isn't UTF-8")?;
        self.transaction(|tx| tx.call("InstallFiles", &(0u64, &[file][..])), |_, _| {}, progress)
    }

    /// Runs one transaction, started by `start`, to its end: `on_package` gets
    /// its `Package` signals, `progress` its status.
    fn transaction(
        &self,
        start: impl FnOnce(&Transaction<'_>) -> Result<()>,
        mut on_package: impl FnMut(u32, String),
        progress: &Progress,
    ) -> Result<()> {
        let reply = self.connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "CreateTransaction", &())?;
        let path: OwnedObjectPath = reply.body().deserialize()?;
        // Listening before it starts, so no signal is missed.
        let rule = MatchRule::builder().msg_type(Type::Signal).path(path.clone())?.build();
        let messages = MessageIterator::for_match_rule(rule, &self.connection, Some(256))?;
        let tx = Transaction { connection: &self.connection, path: &path };
        tx.call("SetHints", &(&["interactive=true"][..],))?;
        start(&tx)?;
        let (mut status, mut percentage) = (0u32, PERCENTAGE_UNKNOWN);
        let mut error = None;
        for message in messages {
            let message = message?;
            let header = message.header();
            let body = message.body();
            match header.member().map(|member| member.as_str()) {
                Some("Package") => {
                    let (info, id, _summary): (u32, String, String) = body.deserialize()?;
                    on_package(info, id);
                }
                Some("ErrorCode") => {
                    let (code, details): (u32, String) = body.deserialize()?;
                    log::warn!("PackageKit error {code}: {details}");
                    error.get_or_insert(error_message(code, &details));
                }
                Some("PropertiesChanged") => {
                    let (_, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) = body.deserialize()?;
                    if let Some(value) = changed.get("Status") {
                        status = u32::try_from(value).unwrap_or(status);
                    }
                    if let Some(value) = changed.get("Percentage") {
                        percentage = u32::try_from(value).unwrap_or(percentage);
                    }
                    let fraction = (percentage < PERCENTAGE_UNKNOWN).then(|| percentage as f32 / 100.0);
                    if let Some(text) = status_text(status) {
                        progress.set(text, fraction);
                    }
                }
                Some("Finished") => {
                    let (exit, _runtime): (u32, u32) = body.deserialize()?;
                    return match exit {
                        EXIT_SUCCESS => Ok(()),
                        EXIT_CANCELLED | EXIT_CANCELLED_PRIORITY => bail!("Cancelled"),
                        _ => Err(anyhow!(error.unwrap_or_else(|| format!("PackageKit failed (exit {exit})")))),
                    };
                }
                _ => {}
            }
        }
        bail!("PackageKit stopped answering")
    }
}

struct Transaction<'a> {
    connection: &'a Connection,
    path: &'a OwnedObjectPath,
}

impl Transaction<'_> {
    fn call<B>(&self, method: &str, body: &B) -> Result<()>
    where
        B: serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        self.connection
            .call_method(Some(SERVICE), self.path.as_str(), Some(TRANSACTION), method, body)
            .with_context(|| format!("PackageKit's {method}"))?;
        Ok(())
    }
}

/// What the user reads for PackageKit's error `code` (`PkErrorEnum`).
fn error_message(code: u32, details: &str) -> String {
    match code {
        2 => "No network connection".into(),
        17 => "Cancelled".into(),
        26 => "Another program is installing software; try again once it's done".into(),
        46 => "Not enough disk space".into(),
        48 => "Not authorised: the password was cancelled or wrong".into(),
        _ => {
            let details = details.lines().next().unwrap_or_default().trim();
            if details.is_empty() { format!("Installing failed (PackageKit error {code})") } else { details.to_string() }
        }
    }
}

/// What a transaction's `Status` (`PkStatusEnum`) shows; `None` for ones not
/// worth a change of text.
fn status_text(status: u32) -> Option<&'static str> {
    Some(match status {
        1 | 30 => "Waiting for other installs…",
        2 | 3 | 4 | 5 | 13 | 27 => "Preparing…",
        8 | 20 | 21 | 22 => "Downloading…",
        9 | 10 | 16 | 35 | 36 => "Installing…",
        14 => "Checking signatures…",
        31 => "Waiting for your password…",
        11 => "Finishing…",
        _ => return None,
    })
}
