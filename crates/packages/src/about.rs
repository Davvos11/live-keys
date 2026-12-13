//! How the UI tells of each recommended plugin, beside where it comes from
//! (`recommended.rs`): the name its source lines use, a note to read before
//! installing it, and its archives' sizes. By `PluginInfo::id`.

use crate::PluginArchive;

/// How the UI tells of a recommended plugin.
pub struct About {
    /// What its source lines call it: "Surge" in "Surge's own download".
    pub name: &'static str,
    /// What to know before installing it, behind an (i) on its row or card.
    pub note: Option<&'static str>,
    /// Its archives' sizes, by URL: (url, download MB, installed MB). An
    /// archive missing here shows no size.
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
        "http://gareus.org/oss/lv2/b_synth",
        About {
            name: "setBfree",
            note: None,
            archive_sizes: &[("https://x42-plugins.com/x42/linux/setBfree-v0.8.17-x86_64.tar.gz", 5, 7)],
        },
    ),
    (
        "clap:org.surge-synth-team.surge-xt",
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
    ("clap:audio.vital.synth", About { name: "Vital", note: None, archive_sizes: &[] }),
    (
        "vst3:ABCDEF019182FAEB4D62647344697374",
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
];

/// How the UI tells of the recommended plugin `plugin_id`.
pub fn about(plugin_id: &str) -> Option<&'static About> {
    ABOUT.iter().find(|(id, _)| *id == plugin_id).map(|(_, about)| about)
}
