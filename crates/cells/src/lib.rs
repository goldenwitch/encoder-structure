//! Encoders that teach themselves.
//!
//! [`habits`] learns what tends to follow what. [`listening`] works out what was said under the
//! noise, given those habits. [`cell`] puts the two together into one closed encoder.

pub mod cell;
pub mod graph;
pub mod habits;
pub mod listening;
pub mod network;
