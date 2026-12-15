//! The sims share one seedable per-thread generator.
#[cfg(test)]
pub use crate::modules::toplevel::rain::random::seed;
pub use crate::modules::toplevel::rain::random::{random_range, random01};
