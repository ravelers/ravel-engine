//! Ravel: a story engine for choice-driven text adventures with stats, skills and dice.
//!
//! Writers use Ravel Script (see `script` and [`GUIDE`]); it compiles to a [`story::Story`],
//! which [`engine::Session`] plays one choice at a time.

pub mod character;
pub mod dice;
pub mod engine;
pub mod script;
pub mod story;
pub mod walk;

/// The Ravel Script guide for writers, in Markdown.
pub const GUIDE: &str = include_str!("../docs/ravel-script.md");

/// Runs the README's Rust example as a doctest.
#[doc = include_str!("../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;
