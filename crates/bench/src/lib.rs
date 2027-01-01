//! The test bench: signals to listen to, noise to hear them through, and meters to read.
//!
//! Everything here is known to the experimenter and hidden from the encoders. An encoder is handed
//! the bits it hears and nothing else.

pub mod ctw;
pub mod knowing;
pub mod meters;
pub mod noise;
pub mod rng;
pub mod signal;

/// One bit, stored as 0 or 1.
pub type Bit = u8;
