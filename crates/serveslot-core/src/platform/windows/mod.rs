//! Windows implementation of [`crate::platform`] (faz-3/02c). Plugins run
//! in a Job object each; the sandbox (AppContainer, faz-3/04) and limits
//! (Job object limits, faz-3/05) are placeholders that report what is
//! missing.

pub mod child;
pub mod limits;
pub mod sandbox;

pub use child::Group;
