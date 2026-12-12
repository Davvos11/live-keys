//! live-keys' sampled orchestral instruments, on the samples of Versilian
//! Studios' Chamber Orchestra 2 Community Edition (VSCO 2 CE, CC0), played by
//! the SFZ engine through our own SFZs (adapted from VSCO's by the scripts in
//! `gen/`, with levels and loop points of our own). One instrument per family
//! ([`FAMILIES`]), each with its own download.
//!
//! No host code: a front-end (live-keys' built-in one) loads an instrument and
//! wraps a `Synth` of it in an `SfzEngine`, as for the piano. The samples aren't
//! part of the build: [`samples::install`] downloads the files an instrument needs
//! into [`samples::default_sample_dir`].

pub mod brass;
pub mod family;
pub mod mallets;
pub mod strings;
pub mod woodwinds;
pub mod samples;
pub mod saxophones;

pub use family::Family;

/// Every orchestral instrument.
pub const FAMILIES: &[&Family] = &[&strings::FAMILY, &brass::FAMILY, &woodwinds::FAMILY, &mallets::FAMILY, &saxophones::FAMILY];
