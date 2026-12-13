//! Where each recommended third-party plugin comes from, by `PluginInfo::id`.
//! Fedora and Arch names are left out until checked on those systems.

use crate::{Family, Sources, VendorPackage};

const RECOMMENDED: &[(&str, Sources)] = &[
    (
        "http://gareus.org/oss/lv2/b_synth",
        Sources {
            packages: &[(Family::Debian, &["setbfree"])],
            vendor: &[],
            website: Some("https://github.com/pantherb/setBfree"),
        },
    ),
    (
        "clap:org.surge-synth-team.surge-xt",
        Sources {
            // Not in Ubuntu (26.04); also the vendor package's name, so Resolve
            // sees it installed after a vendor install.
            packages: &[(Family::Debian, &["surge-xt"])],
            vendor: &[VendorPackage {
                family: Family::Debian,
                arch: "x86_64",
                url: "https://github.com/surge-synthesizer/releases-xt/releases/download/1.3.4/surge-xt-linux-x64-1.3.4.deb",
                sha256: "a6e55064487f624147d515b9ae5fc79a568b69746675b2083abde628ca7bb151",
            }],
            website: Some("https://surge-synthesizer.github.io/"),
        },
    ),
    (
        "clap:audio.vital.synth",
        // Downloads need an account. The free tier's page: the front page's big button
        // is the paid Pro.
        Sources { packages: &[], vendor: &[], website: Some("https://account.vital.audio/basic") },
    ),
];

/// Where the plugin with `PluginInfo::id` `plugin_id` comes from, if it's one
/// live-keys recommends.
pub fn sources(plugin_id: &str) -> Option<&'static Sources> {
    RECOMMENDED.iter().find(|(id, _)| *id == plugin_id).map(|(_, sources)| sources)
}
