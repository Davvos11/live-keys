//! How the UI tells of each recommended package, beside where it comes from
//! (`recommended.rs`): the name its source lines use, a note to read before
//! installing it, and its archives' sizes. By `Package::name`; looked up by any
//! of its plugins' `PluginInfo::id`s.

use crate::PluginArchive;

/// How the UI tells of a recommended package.
pub struct About {
    /// What its source lines call it: "Surge" in "Surge's own download".
    pub name: &'static str,
    /// What to know before installing it, behind an (i) on its row or card.
    pub note: Option<&'static str>,
    /// Its archives' sizes, by URL: (url, download MB, installed MB), rounded
    /// up; installed is what's unpacked into the plugin folders. An archive
    /// missing here shows no size.
    pub archive_sizes: &'static [(&'static str, u32, u32)],
}

impl About {
    /// `archive`'s sizes in MB (download, installed), if known.
    pub fn archive_size(&self, archive: &PluginArchive) -> Option<(u32, u32)> {
        self.archive_sizes.iter().find(|(url, ..)| *url == archive.url).map(|&(_, download, installed)| (download, installed))
    }
}

const ABOUT: &[(&str, About)] = &[
    (
        "setbfree",
        About {
            name: "setBfree",
            note: None,
            archive_sizes: &[("https://x42-plugins.com/x42/linux/setBfree-v0.8.17-x86_64.tar.gz", 5, 7)],
        },
    ),
    (
        "surge-xt",
        About {
            name: "Surge",
            note: None,
            archive_sizes: &[(
                "https://github.com/surge-synthesizer/releases-xt/releases/download/1.3.4/surge-xt-linux-x86_64-1.3.4.tar.gz",
                350,
                385,
            )],
        },
    ),
    ("vital", About { name: "Vital", note: None, archive_sizes: &[] }),
    (
        "sledge-distortion",
        About {
            name: "Sledge Distortion",
            note: Some(
                "It sends anonymous bug reports and a daily usage ping by default; you can turn them off in its Settings.",
            ),
            archive_sizes: &[(
                "https://github.com/elarmuzik1993/Distortion/releases/download/v2.6.0/SledgeDistortion-2.6.0-Linux.tar.gz",
                9,
                18,
            )],
        },
    ),
    (
        "lsp-plugins",
        About {
            name: "LSP",
            note: None,
            archive_sizes: &[(
                "https://github.com/lsp-plugins/lsp-plugins/releases/download/1.2.37/lsp-plugins-1.2.37-Linux-x86_64.7z",
                39,
                43,
            )],
        },
    ),
    (
        "dragonfly-reverb",
        About {
            name: "Dragonfly",
            note: None,
            archive_sizes: &[(
                "https://github.com/michaelwillis/dragonfly-reverb/releases/download/3.2.10/dragonfly-reverb-3.2.10-linux-x86_64.tar.xz",
                3,
                14,
            )],
        },
    ),
    (
        "zam-plugins",
        About {
            name: "ZAM",
            note: None,
            archive_sizes: &[(
                "https://github.com/zamaudio/zam-plugins/releases/download/4.5/zam-plugins-4.5-linux-x86_64.tar.xz",
                40,
                55,
            )],
        },
    ),
    ("x42-plugins", About { name: "x42", note: None, archive_sizes: &[] }),
    (
        "x42-whirl",
        About {
            name: "x42",
            note: None,
            archive_sizes: &[("https://x42-plugins.com/x42/linux/x42-whirl-v0.8.17-x86_64.tar.gz", 5, 5)],
        },
    ),
];

/// How the UI tells of the recommended plugin `plugin_id`'s package.
pub fn about(plugin_id: &str) -> Option<&'static About> {
    let package = crate::package(plugin_id)?;
    ABOUT.iter().find(|(name, _)| *name == package.name).map(|(_, about)| about)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keyed by strings: a renamed package or a new archive URL would quietly
    /// lose its name or size.
    #[test]
    fn every_entry_names_a_package_and_its_archives() {
        for (name, about) in ABOUT {
            let package = crate::recommended::by_name(name).unwrap_or_else(|| panic!("no package {name}"));
            for (url, ..) in about.archive_sizes {
                assert!(package.sources.archives.iter().any(|archive| archive.url == *url), "{name}: {url}");
            }
        }
    }
}
