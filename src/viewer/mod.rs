//! viewer/mod.rs — 查看模式栈（probe 枚举 / 注册表读取 / 转储 / 终端渲染）

pub(crate) mod display;
pub(crate) mod endpoint;
pub(crate) mod probe;
pub(crate) mod reg;
pub(crate) mod regdump;

pub(crate) use probe::App;
