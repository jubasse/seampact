//! The fast CI tier, run as `cargo xtask ci <command>`: what a change needs checked, and the checks.

mod command;
mod crate_graph;
mod outside_reads;
mod plan;
mod selection;
mod selection_table;
mod touched_paths;

pub use command::run;
