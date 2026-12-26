//! Install, uninstall and update steps for EasyKey 2.0 (requirements §4,
//! §5). The installer and the shell share this crate, so both agree on
//! names, paths and what counts as a genuine package.

pub mod icon;
pub mod journal;
pub mod legacy;
pub mod manifest;
pub mod names;
pub mod package;
pub mod packed;
mod task;
pub mod today;

pub use task::task_xml;

#[cfg(windows)]
pub mod win;
