//! live-keys' sampled orchestral instruments, on the samples of Versilian
//! Studios' Chamber Orchestra 2 Community Edition (VSCO 2 CE, CC0), played by
//! the SFZ engine through our own SFZs (adapted from VSCO's, with loop points
//! of our own). One instrument per family, each with its own download: so far
//! [`strings`].
//!
//! No host code: a front-end (live-keys' built-in one) loads an instrument and
//! wraps a `Synth` of it in an `SfzEngine`, as for the piano. The samples aren't
//! part of the build: [`vsco::install`] downloads the files an instrument needs
//! into [`vsco::default_sample_dir`].

pub mod strings;
pub mod vsco;
