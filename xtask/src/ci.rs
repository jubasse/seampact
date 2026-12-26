//! The fast CI tier, run as `cargo xtask ci <command>`: what a change needs checked, and the checks.

mod app;
mod binary;
mod checks;
mod command;
mod crate_graph;
mod oracle_words;
mod outside_reads;
mod plan;
mod runtime;
mod rust_tests;
mod selection;
mod selection_table;
mod touched_paths;
mod typescript;

pub use command::run;
