//! The sims share one seedable per-thread generator.
#[cfg(test)]
pub use crate::modules::rain::random::seed;
pub use crate::modules::rain::random::{random_range, random01};
