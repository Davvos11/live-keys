//! Where each recommended third-party plugin comes from: packages of plugins,
//! each with the `PluginInfo::id`s it provides. Package names per family as
//! checked against each distribution's archive (`docs/design/plugins.md`,
//! Part D); archives pinned by a SHA-256 of our own, from a download of the
//! file (cross-checked against the vendor's checksums where published). The ids
//! are the ones the scan reports for the unpacked archive; the archives take
//! the format the distributions' packages give (LV2, except Surge's CLAP and
//! Sledge's VST3), so a plugin keeps its id whichever way it was installed.

use crate::{ArchiveKind, Extract, Family, Folder, Os, Package, PluginArchive, Sources, VendorPackage};

/// Dragonfly Reverb's LV2 bundles, in its Linux and Windows archives alike.
const DRAGONFLY_LV2: &[Extract] = &[
    Extract { path: "dragonfly-reverb-3.2.10/DragonflyHallReverb.lv2", folder: Folder::Lv2 },
    Extract { path: "dragonfly-reverb-3.2.10/DragonflyRoomReverb.lv2", folder: Folder::Lv2 },
    Extract { path: "dragonfly-reverb-3.2.10/DragonflyPlateReverb.lv2", folder: Folder::Lv2 },
    Extract { path: "dragonfly-reverb-3.2.10/DragonflyEarlyReflections.lv2", folder: Folder::Lv2 },
];

/// ZAM's LV2 bundles, one per plugin, in its Linux and Windows archives alike.
const ZAM_LV2: &[Extract] = &[
    Extract { path: "zam-plugins-4.5/ZaMaximX2.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZaMultiComp.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZaMultiCompX2.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamAutoSat.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamComp.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamCompX2.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamDelay.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamDynamicEQ.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamEQ2.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamEcho.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamGEQ31.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamGate.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamGateX2.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamGrains.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamHeadX2.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamNoise.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamPhono.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamTube.lv2", folder: Folder::Lv2 },
    Extract { path: "zam-plugins-4.5/ZamVerb.lv2", folder: Folder::Lv2 },
];

const PACKAGES: &[Package] = &[
    Package {
        name: "setbfree",
        // The x42 archives hold only the organ; the distributions' packages
        // also have x42 Whirl (`b_whirl`), listed as a package of its own
        // (`x42-whirl`) for that reason.
        plugins: &["http://gareus.org/oss/lv2/b_synth"],
        sources: Sources {
            packages: &[
                (Family::Debian, &["setbfree"]),
                (Family::Fedora, &["lv2-setBfree-plugins"]),
                (Family::Arch, &["setbfree-lv2"]),
            ],
            vendor: &[],
            // x42-plugins.com: the Linux tarball (its sha1sum and md5sum
            // matched); for Windows and macOS its LV2-only zips (no checksums
            // published; the macOS build is i386/x86_64/ppc, no arm64).
            archives: &[
                PluginArchive {
                    os: Os::Linux,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/linux/setBfree-v0.8.17-x86_64.tar.gz",
                    sha256: "fa3aec4978396e619ebbca1429f06f5465cf2c036302878d23824b826f8e74ae",
                    kind: ArchiveKind::TarGz,
                    extract: &[Extract { path: "setBfree/b_synth.lv2", folder: Folder::Lv2 }],
                },
                PluginArchive {
                    os: Os::Windows,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/win/setBfree-lv2-w64-v0.8.17.zip",
                    sha256: "1b87222e252489d3dc631602313c778d34336eee5e80d3bb656888830684a2fe",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract { path: "b_synth.lv2", folder: Folder::Lv2 }],
                },
                PluginArchive {
                    os: Os::MacOs,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/osx/setBfree-lv2-osx-v0.8.17.zip",
                    sha256: "24c2320ef04d2b3e960eec29c7f23590660177b601f192b5e96d8f8870e9f6d8",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract { path: "b_synth.lv2", folder: Folder::Lv2 }],
                },
            ],
            website: Some("https://github.com/pantherb/setBfree"),
        },
    },
    Package {
        name: "surge-xt",
        plugins: &["clap:org.surge-synth-team.surge-xt"],
        sources: Sources {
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
            // The full archives, not "plugins only": those lack the factory
            // data (patches, wavetables). On Linux Surge looks for it in
            // `$XDG_DATA_HOME/surge-xt` (`~/.local/share/surge-xt`) before
            // `/usr/share/surge-xt`; on Windows first in a `SurgeXTData` folder
            // beside its binary or above it (the portable archive's layout), so
            // that goes into the CLAP folder too. macOS has only a `.dmg` with
            // the data. (The vendor's checksums are MD5: matched.)
            archives: &[
                PluginArchive {
                    os: Os::Linux,
                    arch: "x86_64",
                    url: "https://github.com/surge-synthesizer/releases-xt/releases/download/1.3.4/surge-xt-linux-x86_64-1.3.4.tar.gz",
                    sha256: "fdd578eea384f5ec1b40cd26936b213dc75438a18a787b21227f941d2a680ecd",
                    kind: ArchiveKind::TarGz,
                    extract: &[
                        Extract { path: "lib/clap/Surge XT.clap", folder: Folder::Clap },
                        Extract { path: "share/surge-xt", folder: Folder::Data },
                    ],
                },
                PluginArchive {
                    os: Os::Windows,
                    arch: "x86_64",
                    url: "https://github.com/surge-synthesizer/releases-xt/releases/download/1.3.4/surge-xt-win64-1.3.4-portable-install.zip",
                    sha256: "a5f2376702ad218c0382640ed0c7b9ebb222ba2410a210879899c0f726859d8e",
                    kind: ArchiveKind::Zip,
                    extract: &[
                        Extract { path: "Surge Synth Team/Surge XT.clap", folder: Folder::Clap },
                        Extract { path: "Surge Synth Team/SurgeXTData", folder: Folder::Clap },
                    ],
                },
            ],
            website: Some("https://surge-synthesizer.github.io/"),
        },
    },
    Package {
        name: "vital",
        plugins: &["clap:audio.vital.synth"],
        // Downloads need an account. The free tier's page: the front page's big button
        // is the paid Pro.
        sources: Sources {
            packages: &[],
            vendor: &[],
            archives: &[],
            website: Some("https://account.vital.audio/basic"),
        },
    },
    Package {
        name: "avldrums",
        plugins: &[
            "http://gareus.org/oss/lv2/avldrums#BlackPearl",
            "http://gareus.org/oss/lv2/avldrums#BlackPearlMulti",
            "http://gareus.org/oss/lv2/avldrums#BlondeBop",
            "http://gareus.org/oss/lv2/avldrums#BlondeBopMulti",
            "http://gareus.org/oss/lv2/avldrums#BlondeBopHR",
            "http://gareus.org/oss/lv2/avldrums#BlondeBopHRMulti",
            "http://gareus.org/oss/lv2/avldrums#BuskmansHoliday",
            "http://gareus.org/oss/lv2/avldrums#RedZeppelin",
            "http://gareus.org/oss/lv2/avldrums#RedZeppelinMulti",
        ],
        sources: Sources {
            packages: &[(Family::Debian, &["avldrums.lv2"]), (Family::Arch, &["avldrums.lv2"])],
            vendor: &[],
            // As setBfree's: x42-plugins.com's tarball (sha1sum and md5sum
            // matched) and LV2-only zips (no checksums; macOS without arm64).
            archives: &[
                PluginArchive {
                    os: Os::Linux,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/linux/x42-avldrums-v0.7.6-x86_64.tar.gz",
                    sha256: "5fd4024b2968f021a60407b8d5a672753e6df03dc44b1021557b68f28a7107bc",
                    kind: ArchiveKind::TarGz,
                    extract: &[Extract { path: "x42-avldrums/avldrums.lv2", folder: Folder::Lv2 }],
                },
                PluginArchive {
                    os: Os::Windows,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/win/x42-avldrums-lv2-w64-v0.7.6.zip",
                    sha256: "de4d5c612f091e668b1c68b4968e5449cabfff65c45504bd574efdaaa4660d4e",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract { path: "avldrums.lv2", folder: Folder::Lv2 }],
                },
                PluginArchive {
                    os: Os::MacOs,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/osx/x42-avldrums-lv2-osx-v0.7.6.zip",
                    sha256: "8b4e433ec3218e955ef595756bbe57673398e0b06d83541ee4ad24444ee169c0",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract { path: "avldrums.lv2", folder: Folder::Lv2 }],
                },
            ],
            website: Some("https://x42-plugins.com/x42/x42-avldrums"),
        },
    },
    Package {
        name: "dragonfly-reverb",
        // The Hall's LV2 URI is the project's page, the others' are URNs.
        plugins: &[
            "https://github.com/michaelwillis/dragonfly-reverb",
            "urn:dragonfly:room",
            "urn:dragonfly:plate",
            "urn:dragonfly:early",
        ],
        sources: Sources {
            packages: &[(Family::Debian, &["dragonfly-reverb-lv2"]), (Family::Arch, &["dragonfly-reverb-lv2"])],
            vendor: &[],
            // No checksums from the vendor: ours match the Open Audio Stack
            // registry's. macOS has only `.dmg`s.
            archives: &[
                PluginArchive {
                    os: Os::Linux,
                    arch: "x86_64",
                    url: "https://github.com/michaelwillis/dragonfly-reverb/releases/download/3.2.10/dragonfly-reverb-3.2.10-linux-x86_64.tar.xz",
                    sha256: "59f1593120de82e31dd194e2ab1536af14fec2b3ec6ec45abf6d9c8ac02ef430",
                    kind: ArchiveKind::TarXz,
                    extract: DRAGONFLY_LV2,
                },
                PluginArchive {
                    os: Os::Windows,
                    arch: "x86_64",
                    url: "https://github.com/michaelwillis/dragonfly-reverb/releases/download/3.2.10/dragonfly-reverb-3.2.10-win64.zip",
                    sha256: "ca5f35f9dcd9a33f06490d3c92f04061a1a798cb81257d5ca5851bdda0824c66",
                    kind: ArchiveKind::Zip,
                    extract: DRAGONFLY_LV2,
                },
            ],
            website: Some("https://michaelwillis.github.io/dragonfly-reverb/"),
        },
    },
    Package {
        name: "zam-plugins",
        plugins: &[
            "urn:zamaudio:ZaMaximX2",
            "urn:zamaudio:ZaMultiComp",
            "urn:zamaudio:ZaMultiCompX2",
            "urn:zamaudio:ZamAutoSat",
            "urn:zamaudio:ZamComp",
            "urn:zamaudio:ZamCompX2",
            "urn:zamaudio:ZamDelay",
            "urn:zamaudio:ZamDynamicEQ",
            "urn:zamaudio:ZamEQ2",
            "urn:zamaudio:ZamEcho",
            "urn:zamaudio:ZamGEQ31",
            "urn:zamaudio:ZamGate",
            "urn:zamaudio:ZamGateX2",
            "urn:zamaudio:ZamGrains",
            "urn:zamaudio:ZamHeadX2",
            "urn:zamaudio:ZamNoise",
            "urn:zamaudio:ZamPhono",
            "urn:zamaudio:ZamTube",
            "urn:zamaudio:ZamVerb",
        ],
        sources: Sources {
            // Debian sid splits `zam-plugins` per format (`zam-plugins-lv2`…);
            // Ubuntu 26.04 still has the one package.
            packages: &[
                (Family::Debian, &["zam-plugins"]),
                (Family::Fedora, &["lv2-zam-plugins"]),
                (Family::Arch, &["zam-plugins-lv2"]),
            ],
            vendor: &[],
            // Checksums: GitHub's digests of the release's files matched.
            // macOS has only `.dmg`s.
            archives: &[
                PluginArchive {
                    os: Os::Linux,
                    arch: "x86_64",
                    url: "https://github.com/zamaudio/zam-plugins/releases/download/4.5/zam-plugins-4.5-linux-x86_64.tar.xz",
                    sha256: "16b022cce2998d11d3dbcf15aa6fe176cd14576cad42250ae8cfc56d1b7add7a",
                    kind: ArchiveKind::TarXz,
                    extract: ZAM_LV2,
                },
                PluginArchive {
                    os: Os::Windows,
                    arch: "x86_64",
                    url: "https://github.com/zamaudio/zam-plugins/releases/download/4.5/zam-plugins-4.5-win64.zip",
                    sha256: "745990b0acdda1cc319cd55aafdf61b6f258015810f310abd31d8bbe849e4da8",
                    kind: ArchiveKind::Zip,
                    extract: ZAM_LV2,
                },
            ],
            website: Some("https://github.com/zamaudio/zam-plugins"),
        },
    },
    Package {
        name: "lsp-plugins",
        // Some 200 plugins in one LV2 bundle.
        plugins: &["http://lsp-plug.in/plugins/lv2/*"],
        sources: Sources {
            packages: &[
                (Family::Debian, &["lsp-plugins-lv2"]),
                (Family::Fedora, &["lsp-plugins-lv2"]),
                (Family::Arch, &["lsp-plugins-lv2"]),
            ],
            vendor: &[],
            // Linux only (the Windows builds are sold, macOS has none). GitHub's
            // digest matched.
            archives: &[PluginArchive {
                os: Os::Linux,
                arch: "x86_64",
                url: "https://github.com/lsp-plugins/lsp-plugins/releases/download/1.2.37/lsp-plugins-1.2.37-Linux-x86_64.7z",
                sha256: "bbdfbfce4591ea07e7ac9dac0b1aca8ea7ccf9d850aafbf9ac0a347a1340ee55",
                kind: ArchiveKind::SevenZ,
                extract: &[Extract {
                    path: "lsp-plugins-1.2.37-Linux-x86_64/LV2/lsp-plugins.lv2",
                    folder: Folder::Lv2,
                }],
            }],
            website: Some("https://lsp-plug.in/"),
        },
    },
    Package {
        name: "x42-plugins",
        // The bundles of Debian's `x42-plugins`, by URI. x42 publishes each
        // plugin as an archive of its own, not the collection: packages only.
        plugins: &[
            "http://gareus.org/oss/lv2/balance*",
            "http://gareus.org/oss/lv2/controlfilter*",
            "http://gareus.org/oss/lv2/darc*",
            "http://gareus.org/oss/lv2/dpl*",
            "http://gareus.org/oss/lv2/fat1*",
            "http://gareus.org/oss/lv2/fil4*",
            "http://gareus.org/oss/lv2/matrixmixer*",
            "http://gareus.org/oss/lv2/meters*",
            "http://gareus.org/oss/lv2/mididebug*",
            "http://gareus.org/oss/lv2/midifilter*",
            "http://gareus.org/oss/lv2/midigen*",
            "http://gareus.org/oss/lv2/midimap*",
            "http://gareus.org/oss/lv2/mixtri*",
            "http://gareus.org/oss/lv2/nodelay*",
            "http://gareus.org/oss/lv2/onsettrigger*",
            "http://gareus.org/oss/lv2/phaserotate*",
            "http://gareus.org/oss/lv2/sisco*",
            "http://gareus.org/oss/lv2/spectra*",
            "http://gareus.org/oss/lv2/stepseq*",
            "http://gareus.org/oss/lv2/stereoroute*",
            "http://gareus.org/oss/lv2/testsignal*",
            "http://gareus.org/oss/lv2/tuna*",
            "http://gareus.org/oss/lv2/xfade*",
            "http://gareus.org/oss/lv2/zeroconvolv*",
        ],
        sources: Sources {
            packages: &[
                (Family::Debian, &["x42-plugins"]),
                (Family::Fedora, &["lv2-x42-plugins"]),
                (Family::Arch, &["x42-plugins-lv2"]),
            ],
            vendor: &[],
            archives: &[],
            website: Some("https://x42-plugins.com/"),
        },
    },
    Package {
        // x42 Whirl, the rotary speaker: the distributions ship it with
        // setBfree (one source package), x42 as archives of its own.
        name: "x42-whirl",
        plugins: &["http://gareus.org/oss/lv2/b_whirl*"],
        sources: Sources {
            packages: &[
                (Family::Debian, &["setbfree"]),
                (Family::Fedora, &["lv2-setBfree-plugins"]),
                (Family::Arch, &["setbfree-lv2"]),
            ],
            vendor: &[],
            // As setBfree's: x42-plugins.com's tarball (sha1sum and md5sum
            // matched) and LV2-only zips (no checksums; macOS without arm64).
            archives: &[
                PluginArchive {
                    os: Os::Linux,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/linux/x42-whirl-v0.8.17-x86_64.tar.gz",
                    sha256: "b57472c437582c6e74e44d4dcff9da2a51439f1f7eec8327c44b4a5f1782b6b0",
                    kind: ArchiveKind::TarGz,
                    extract: &[Extract { path: "x42-whirl/b_whirl.lv2", folder: Folder::Lv2 }],
                },
                PluginArchive {
                    os: Os::Windows,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/win/x42-whirl-lv2-w64-v0.8.17.zip",
                    sha256: "9b329bd0e73bc016389bbda36ef221e3f41cd4233271c64ce9dc5e9816b8fc1a",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract { path: "b_whirl.lv2", folder: Folder::Lv2 }],
                },
                PluginArchive {
                    os: Os::MacOs,
                    arch: "x86_64",
                    url: "https://x42-plugins.com/x42/osx/x42-whirl-lv2-osx-v0.8.17.zip",
                    sha256: "e29545166c165f765db13955bd21fc4f700d66826eb5837dda8eb06699b88830",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract { path: "b_whirl.lv2", folder: Folder::Lv2 }],
                },
            ],
            website: Some("https://x42-plugins.com/x42/x42-whirl"),
        },
    },
    Package {
        name: "calf",
        // Source only from the vendor: packages only.
        plugins: &["http://calf.sourceforge.net/plugins/*"],
        sources: Sources {
            packages: &[
                (Family::Debian, &["calf-plugins"]),
                (Family::Fedora, &["lv2-calf-plugins"]),
                (Family::Arch, &["calf"]),
            ],
            vendor: &[],
            archives: &[],
            website: Some("https://calf-studio-gear.org/"),
        },
    },
    Package {
        // Sledge Distortion (Monolit Beatz): in no distribution. Its sha256s match the release's SHA256SUMS. The
        // Windows build needs the VC++ 2015–2022 runtime (the archive's
        // `vc_redist.x64.exe`, not run by us); the macOS one is universal.
        name: "sledge-distortion",
        plugins: &["vst3:ABCDEF019182FAEB4D62647344697374"],
        sources: Sources {
            packages: &[],
            vendor: &[],
            archives: &[
                PluginArchive {
                    os: Os::Linux,
                    arch: "x86_64",
                    url: "https://github.com/elarmuzik1993/Distortion/releases/download/v2.6.0/SledgeDistortion-2.6.0-Linux.tar.gz",
                    sha256: "531f14b854b747f0ab807ba3a02f8e5eb8e2b7d419c372db410c9dd968810cce",
                    kind: ArchiveKind::TarGz,
                    extract: &[Extract {
                        path: "SledgeDistortion-2.6.0-Linux/Sledge Distortion.vst3",
                        folder: Folder::Vst3,
                    }],
                },
                PluginArchive {
                    os: Os::Windows,
                    arch: "x86_64",
                    url: "https://github.com/elarmuzik1993/Distortion/releases/download/v2.6.0/SledgeDistortion-2.6.0-Windows.zip",
                    sha256: "4ae3fd398dd6a73f7dd55e695ce6371e3e608d9c787f77fb7e990ba9a8526471",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract { path: "Sledge Distortion.vst3", folder: Folder::Vst3 }],
                },
                PluginArchive {
                    os: Os::MacOs,
                    arch: "x86_64",
                    url: "https://github.com/elarmuzik1993/Distortion/releases/download/v2.6.0/SledgeDistortion-2.6.0-macOS.zip",
                    sha256: "1c02aa4c1cc674af33bb9d8f341534b53f9aef66f2a27587103501dfaf2be61e",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract {
                        path: "SledgeDistortion-2.6.0-macOS/Sledge Distortion.vst3",
                        folder: Folder::Vst3,
                    }],
                },
                PluginArchive {
                    os: Os::MacOs,
                    arch: "aarch64",
                    url: "https://github.com/elarmuzik1993/Distortion/releases/download/v2.6.0/SledgeDistortion-2.6.0-macOS.zip",
                    sha256: "1c02aa4c1cc674af33bb9d8f341534b53f9aef66f2a27587103501dfaf2be61e",
                    kind: ArchiveKind::Zip,
                    extract: &[Extract {
                        path: "SledgeDistortion-2.6.0-macOS/Sledge Distortion.vst3",
                        folder: Folder::Vst3,
                    }],
                },
            ],
            website: Some("https://github.com/elarmuzik1993/Distortion"),
        },
    },
];

/// The package providing the plugin with `PluginInfo::id` `plugin_id`, if
/// it's one live-keys recommends.
pub fn package(plugin_id: &str) -> Option<&'static Package> {
    PACKAGES.iter().find(|package| package.has(plugin_id))
}

/// Where the plugin with `PluginInfo::id` `plugin_id` comes from, if it's one
/// live-keys recommends.
pub fn sources(plugin_id: &str) -> Option<&'static Sources> {
    package(plugin_id).map(|package| &package.sources)
}

/// The package named `name`.
#[cfg(test)]
pub(crate) fn by_name(name: &str) -> Option<&'static Package> {
    PACKAGES.iter().find(|package| package.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plugin_has_one_package() {
        let mut names = std::collections::HashSet::new();
        for package in PACKAGES {
            assert!(names.insert(package.name), "two packages named {}", package.name);
            for id in package.plugins {
                // A prefix stands for ids of its own: none matches another package.
                let probe = id.trim_end_matches('*');
                let owners: Vec<_> = PACKAGES.iter().filter(|other| other.has(probe)).map(|other| other.name).collect();
                assert_eq!(owners, [package.name], "{id}");
            }
        }
        assert_eq!(
            package("http://lsp-plug.in/plugins/lv2/para_equalizer_x8_stereo").map(|p| p.name),
            Some("lsp-plugins")
        );
        assert_eq!(package("urn:dragonfly:plate").map(|p| p.name), Some("dragonfly-reverb"));
        assert_eq!(package("http://gareus.org/oss/lv2/b_whirl#simple").map(|p| p.name), Some("x42-whirl"));
    }
}
