//! args/mod.rs — 子命令参数解析（install / stale / config / snapshot / effects）

mod dispatch;
mod parser;

pub(crate) use dispatch::{
    parse_device_file, parse_install, run_config, run_effects, run_snapshot, run_stale,
};
pub(crate) use parser::ArgParser;
