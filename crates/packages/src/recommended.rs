//! Where each recommended third-party plugin comes from, by `PluginInfo::id`.
//! Package names per family as checked against each distribution's archive
//! (`docs/design/plugins.md`, Part D); archives pinned by a SHA-256 of our own,
//! from a download of the file (cross-checked against the vendor's checksums
//! where published).

use crate::{ArchiveKind, Extract, Family, Folder, Os, PluginArchive, Sources, VendorPackage};

const RECOMMENDED: &[(&str, Sources)] = &[
    (
        "http://gareus.org/oss/lv2/b_synth",
        Sources {
            packages: &[
                (Family::Debian, &["setbfree"]),
                (Family::Fedora, &["lv2-setBfree-plugins"]),
                (Family::Arch, &["setbfree-lv2"]),
            ],
            vendor: &[],
            archives: &[],
            website: Some("https://github.com/pantherb/setBfree"),
        },
    ),
    (
        "clap:org.surge-synth-team.surge-xt",
        Sources {
            // Not in Ubuntu (26.04) nor Fedora (COPR only). Debian's is the
            // vendor package's name, so Resolve sees it installed after a vendor
            // install.
            packages: &[(Family::Debian, &["surge-xt"]), (Family::Arch, &["surge-xt-clap"])],
            vendor: &[VendorPackage {
                family: Family::Debian,
                arch: "x86_64",
                url: "https://github.com/surge-synthesizer/releases-xt/releases/download/1.3.4/surge-xt-linux-x64-1.3.4.deb",
                sha256: "a6e55064487f624147d515b9ae5fc79a568b69746675b2083abde628ca7bb151",
            }],
            // The full archive, not "plugins only": that one lacks the factory
            // data (patches, wavetables), which Surge looks for in
            // `$XDG_DATA_HOME/surge-xt` (`~/.local/share/surge-xt`) before
            // `/usr/share/surge-xt`. (The vendor's checksums are MD5: matched.)
            archives: &[PluginArchive {
                os: Os::Linux,
                arch: "x86_64",
                url: "https://github.com/surge-synthesizer/releases-xt/releases/download/1.3.4/surge-xt-linux-x86_64-1.3.4.tar.gz",
                sha256: "fdd578eea384f5ec1b40cd26936b213dc75438a18a787b21227f941d2a680ecd",
                kind: ArchiveKind::TarGz,
                extract: &[
                    Extract { path: "lib/clap/Surge XT.clap", folder: Folder::Clap },
                    Extract { path: "share/surge-xt", folder: Folder::Data },
                ],
            }],
            website: Some("https://surge-synthesizer.github.io/"),
        },
    ),
    (
        "clap:audio.vital.synth",
        // Downloads need an account. The free tier's page: the front page's big button
        // is the paid Pro.
        Sources { packages: &[], vendor: &[], archives: &[], website: Some("https://account.vital.audio/basic") },
    ),
    (
        // Sledge Distortion (Monolit Beatz): in no distribution; for the curated
        // effects to come. Its sha256 matches the release's SHA256SUMS.
        "vst3:ABCDEF019182FAEB4D62647344697374",
        Sources {
            packages: &[],
            vendor: &[],
            archives: &[PluginArchive {
                os: Os::Linux,
                arch: "x86_64",
                url: "https://github.com/elarmuzik1993/Distortion/releases/download/v2.6.0/SledgeDistortion-2.6.0-Linux.tar.gz",
                sha256: "531f14b854b747f0ab807ba3a02f8e5eb8e2b7d419c372db410c9dd968810cce",
                kind: ArchiveKind::TarGz,
                extract: &[Extract { path: "SledgeDistortion-2.6.0-Linux/Sledge Distortion.vst3", folder: Folder::Vst3 }],
            }],
            website: Some("https://github.com/elarmuzik1993/Distortion"),
        },
    ),
];

/// Where the plugin with `PluginInfo::id` `plugin_id` comes from, if it's one
/// live-keys recommends.
pub fn sources(plugin_id: &str) -> Option<&'static Sources> {
    RECOMMENDED.iter().find(|(id, _)| *id == plugin_id).map(|(_, sources)| sources)
}
