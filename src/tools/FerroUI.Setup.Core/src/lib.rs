//! Core diagnostic, setup, configuration, scaffolding, workspace-sync,
//! self-update, and MCP engine for the unified `ferroui` CLI.
//!
//! This crate enforces `#![forbid(unsafe_code)]` and has zero GUI, Skia, or C++
//! dependencies so `ferroui doctor` and `ferroui setup` can run on bare machines
//! before any native graphics or compiler toolchain is installed.

#![forbid(unsafe_code)]

pub mod config;
pub mod crypto;
pub mod env;
pub mod mcp;
pub mod pins;
pub mod probes;
pub mod remediation;
pub mod scaffold;
pub mod updater;
pub mod wizard;
pub mod workspace_sync;
