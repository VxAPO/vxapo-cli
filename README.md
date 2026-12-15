# VxAPO CLI

<!-- 徽章区（待补）：CI 状态 · 许可证 · 最近发布 -->

[中文](#vxapo-cli) · [English](#vxapo-cli-english)

VxAPO CLI 是 VxAPO 的命令行工具，负责设备管理、配置读写与诊断。App（Electron）经提权子进程
调用它完成安装、卸载与验证。CLI 把注册表写入交给 driver 的事务层，自己不决定槽位策略。

阅读顺序：定位与边界 → 命令一览 → 安装与验证 → 交互模式 → 契约 crate → 与 Driver / App 的
边界 → 上手 → 测试 → 参考。

> **在本仓工作前先读 [`AGENTS.md`](AGENTS.md)**（面向人与 AI）：格式由 `cargo fmt` 单一
> 权威决定、提交前须 `git config core.hooksPath .githooks`、**`cargo fmt --all` 会连带
> 格式化 driver 的文件（故一律用 `-p`）**、以及只能用 driver facade 登记的 API。

## 1 · 定位与边界

| CLI 负责 | CLI 不负责 |
|---|---|
| 端点枚举与状态展示（`list` / `status`） | 槽位模式的选择与写入策略（driver `install/selector`） |
| 调用 driver 的安装 / 卸载事务 | 回滚：CLI 没有回滚子命令；App 的 `rollback_install` 失败兜底时改调 `vxapo-cli uninstall` |
| 配置文件读写与旧格式转换（`config`） | 配置的校验规则（边界由 driver 定义，CLI 原样复制内容） |
| 注册表基线快照（`snapshot`） | 实时热重载（driver 侧事件驱动） |
| 效果器参数表透传（`effects schema`） | 参数范围的维护（来源是 driver 的 `effect_param_specs()`） |
| 旧 GUID 残留的查询 / 迁移 / 清理（`stale`） | 设备端点的身份判定（以设备实例 ID 为稳定身份） |

## 2 · 命令一览

| 命令 | 作用 | 关键选项 / 子命令 | 实现位置 |
|---|---|---|---|
| `list` / `status` | 枚举端点 | `--json` 供 App 与脚本消费 | `src/commands/status.rs` |
| `install -d <device>` | 安装 | `--mode`、`--no-child`、`--verify`、`--progress-file`、`--timeout` | `src/commands/install.rs` |
| `uninstall -d <device>` | 卸载 | `-d` 或裸 `<device>` 均可 | `src/commands/uninstall.rs` |
| `register` | 注册 COM CLSID | `--json` 输出 `CliOk`；使用 exe 同级的 `vxapo_driver.dll` | `src/commands/register.rs` |
| `config show -d <device>` | 读配置 | `--json` 输出 `{path, content}` | `src/commands/config.rs` |
| `config set -d <device> -f <file>` | 写配置 | 源文件内容原样写入；`--json` 输出 `CliOk` | 同上 |
| `config convert <old> <out>` | 旧文本配置转 TOML | 一次性迁移；`--json` 输出 `{source, output, toml}` | 同上（转换纯函数在 `src/commands/convert/txt.rs`） |
| `snapshot create` / `diff` / `restore -d <device>` | 注册表基线 | `diff --json` 输出 `{entries, summary}`；`restore` 先卸载 VxAPO，再按基线把第三方 GUID 写回空槽位（见下） | `src/commands/snapshot.rs` |
| `stale list` / `migrate` / `cleanup` / `fix-acl` | 旧 GUID 残留 | 以设备实例 ID 匹配活跃端点 | `src/commands/stale.rs` |
| `effects schema [--json]` | 效果器参数表 | App 据此生成 TS 表 | `src/commands/effects.rs` |
| `help` / 无参数 | 打印帮助 / 进入交互模式 | — | `src/main.rs` |

- **`--verify` 不是默认开启**。`install` 的签名是 `verify: bool`（`src/commands/install.rs`）。
  不传该开关时，`install` 直接调用 driver 的 `install_endpoint`，不跑验证闭环。
- **CLI 没有 `rollback` 子命令**。回滚是 App 侧兜底：`rollback_install`
  （`vxapo-app/electron/ipc.mjs`）改调 `vxapo-cli uninstall`。

`snapshot restore` 的语义（driver `restore_snapshot_baseline` → `RestoreReport`）：

- 先经 `uninstall_endpoint` 卸载 VxAPO；随后在事务内只恢复 `FxProperties` 的 5 个槽位占用：
  把基线中非 VxAPO 的第三方 GUID 写入当前为空的槽位。写入失败时事务回滚到卸载后的状态。
- 当前槽位已被其他 APO 占用、或基线记录为 VxAPO 自身 CLSID 的槽位保留现状并记入
  `skipped_slots`；基线为空且当前仍为空的槽位记入 `empty_slots`；实际写回的槽位名记入
  `restored_slots`；未致命告警记入 `warnings`。
- 不重建 Child APOs 信息区，`ProcessingModes` 与配置开关保持卸载后的状态。
- 基线文件保留供 `snapshot diff` 对照。文本输出分别列出写回槽位、空槽位、跳过槽位与告警，
  并提示需要回到安装态时运行 `install`。
- 基线中的槽位文本由 driver `parse_snapshot_guid` 解析（兼容带花括号与不带花括号两种
  GUID；`(NoKey)` / `(NoValue)` 保持哨兵语义）。

## 3 · 安装与验证

`install --verify` 的执行顺序（`src/commands/install.rs` 与 `src/verify.rs`）：

1. `require_admin()`：非管理员直接失败。
2. `auto_register_driver()`：定位 exe 同级的 `vxapo_driver.dll`，注册 COM CLSID 绑定。
3. 确保 `config.toml` 存在。缺失时写入默认配置（exe 同级模板或内置模板），使验证通过后的
   状态就是最终可用状态。
4. 走验证闭环：停服务 → 启服务 → `CoCreateInstance` → `GetMixFormat` → `Initialize` →
   `test_pipe` 回环。

`--progress-file <path>` 把阶段事件写成 JSON 事件流：`install --verify` 的 `admin` / `resolve` /
`snapshot` / `register` / `config` / `verify` 阶段由 `emit_phase` 发出，App 后端订阅后展示进度。

不带 `--verify` 时，`install` 调 driver 的 `install_endpoint`，随后 CLI 调
`restart_audio_service_wait(10, 15)` 整服重启并确保 `config.toml` 存在。`DisableProtectedAudioDG`、
槽位与 `ProcessingModes` 写入由 driver 在 `install_endpoint` 内完成。

## 4 · 交互模式与语言（`src/tui.rs` / `src/i18n.rs`）

无参数运行进入交互模式。程序先询问语言，再询问模式。

子命令模式默认中文；`--lang zh|en` 或环境变量 `VXAPO_LANG` 指定输出语言，`--lang` 优先。

| 选择 | 模式 | 内容 |
|---|---|---|
| `1` | 查看模式 | 枚举端点，检查槽位 / 格式 / 增强 |
| `2` | Driver 模式 | 安装 / 卸载 / 配置 / 快照 |
| `q` | — | 退出 |

## 5 · 契约 crate（`protocol/`）

本仓是 cargo workspace，成员 `protocol/` 只依赖 serde、serde_json 与 ts-rs，**不依赖 driver**：

- 安装 / 卸载进度事件：`InstallProgressEvent`（`#[serde(tag = "event")]`，六类 variant）。
- 残留列表：`StaleInstall` / `StaleTargetState` / `StaleMatchedBy`。迁移报告：`MigrationReport`。
- App 侧类型由 ts-rs 生成，两端因此不各自维护一份。

进度事件以类型化方式发射（`EventSink::emit` 接收 `impl Serialize`），并有逐字节形状回归测试
锁定输出形状。stale 相关 JSON 在 CLI 侧从 driver 类型映射，`protocol` 因此保持无 driver 依赖。

## 6 · 与 Driver / App 的边界

| 事项 | 决定方 | CLI 的角色 |
|---|---|---|
| 安装模式与子 APO 保留策略 | driver `install/selector` | 透传参数 |
| 数值边界（增益 `[-120,+48]`、段数上限、NaN/inf） | driver | `config set` 原样复制内容。driver 只在内存 clamp |
| 配置模型（`version=1` / `enabled` / `[meta]` / `[[effects]]`） | driver | `config convert` 按当前模型生成 |
| 旧类型名兼容（`maximizer` / `leveler` / `auralenhancer` / `loudnesscorrection`） | driver 解析时映射 | 不做额外处理 |
| 注册表写入 | driver 事务层 | 只调用，不自己拼槽位；注册表根与值名取 driver facade 的 `VXAPO_REG_ROOT` / `DEVICE_TEST_PIPE_VALUE` / `clsid_inproc_server_path` / `audio_engine_apo_path` |

App 不直接写注册表，一律经提权 CLI 执行。

## 7 · 快速上手

前提：Windows 8.1+ 与 Rust（MSVC）工具链。对设备做安装 / 卸载需要管理员权限。

```bash
cargo build --release                      # 产物 vxapo-cli.exe

vxapo-cli list                             # 查设备（序号或 {GUID}）
vxapo-cli install -d 0 --mode SfxEfx --verify   # 安装并跑验证闭环
vxapo-cli snapshot diff -d 0               # 核对注册表变更
vxapo-cli snapshot restore -d 0            # 卸载 VxAPO 并按基线写回第三方槽位
vxapo-cli uninstall -d 0
```

## 8 · 测试

```bash
cargo test --workspace   # vxapo-cli 116 个测试 + vxapo-protocol 15 个测试
cargo clippy --workspace --all-targets -- -D warnings   # 预期退出码 0
```

## 9 · 设计参考与致谢

安装模型（逐设备注册 APO 槽位、把原 APO 保留为子 APO）与验证流程参考了
[Equalizer APO](https://sourceforge.net/projects/equalizerapo/) 的公开实践。本工具是独立实现，
不含 Equalizer APO 代码。Equalizer APO © Jonas Thedering，GPL-2.0。

## 文档与许可

- 项目文档见 [`../vxapo-docs`](../vxapo-docs)，CLI 规范见 [`../vxapo-docs/cli`](../vxapo-docs/cli)。
- 许可证：GPL-3.0-or-later（全文见 [`LICENSE`](LICENSE)）。
  Copyright (C) 2026 VxAPO。本程序**不提供任何担保**，详见 GPL-3.0 第 15、16 条。

---

<a id="vxapo-cli-english"></a>

# VxAPO CLI

<!-- Badges (TODO): CI status · license · latest release -->

[中文](#vxapo-cli) · [English](#vxapo-cli-english)

VxAPO CLI is the command-line tool for VxAPO. It manages devices, reads and writes config,
and runs diagnostics. The App (Electron) calls it as an elevated subprocess for install,
uninstall and verification. The CLI hands registry writes to the driver transaction layer
and does not choose the slot strategy itself.

Reading order: scope and boundaries → commands → install and verification → interactive
mode → contract crate → boundaries with the Driver / App → getting started → tests →
references.

> **Read [`AGENTS.md`](AGENTS.md) before working in this repository** (for humans and AI):
> formatting is decided solely by `cargo fmt`, run `git config core.hooksPath .githooks`
> once per clone, **`cargo fmt --all` also reformats driver's files (always use `-p`)**,
> and only APIs registered in driver's facade may be used.

## 1 · Scope and boundaries

| The CLI owns | The CLI does not own |
|---|---|
| Endpoint enumeration and status output (`list` / `status`) | Slot mode selection and the write strategy (driver `install/selector`) |
| Calls to the driver install / uninstall transaction | Rollback. The CLI has no rollback command. The App's `rollback_install` fallback calls `vxapo-cli uninstall` instead |
| Config read/write and legacy format conversion (`config`) | Config validation rules. The driver defines the bounds, and the CLI copies content verbatim |
| Registry baseline snapshots (`snapshot`) | Hot reload. The driver watches file events |
| Relaying the effect parameter table (`effects schema`) | Parameter range maintenance. The ranges come from the driver's `effect_param_specs()` |
| Query, migration and cleanup of stale GUIDs (`stale`) | Endpoint identity. The driver matches on the device instance ID |

## 2 · Commands

| Command | Purpose | Key options / subcommands | Where implemented |
|---|---|---|---|
| `list` / `status` | Enumerate endpoints | `--json` for the App and scripts | `src/commands/status.rs` |
| `install -d <device>` | Install | `--mode`, `--no-child`, `--verify`, `--progress-file`, `--timeout` | `src/commands/install.rs` |
| `uninstall -d <device>` | Uninstall | `-d` and a bare `<device>` both work | `src/commands/uninstall.rs` |
| `register` | Register the COM CLSID | `--json` prints `CliOk`. Uses `vxapo_driver.dll` next to the executable | `src/commands/register.rs` |
| `config show -d <device>` | Read config | `--json` prints `{path, content}` | `src/commands/config.rs` |
| `config set -d <device> -f <file>` | Write config | Copies the source file verbatim. `--json` prints `CliOk` | same |
| `config convert <old> <out>` | Legacy text config to TOML | One-time migration. `--json` prints `{source, output, toml}` | same (conversion helpers in `src/commands/convert/txt.rs`) |
| `snapshot create` / `diff` / `restore -d <device>` | Registry baseline | `diff --json` prints `{entries, summary}`. `restore` uninstalls VxAPO, then writes baseline third-party GUIDs back into empty slots (see below) | `src/commands/snapshot.rs` |
| `stale list` / `migrate` / `cleanup` / `fix-acl` | Stale GUID records | Matches active endpoints by device instance ID | `src/commands/stale.rs` |
| `effects schema [--json]` | Effect parameter table | The App generates its TS table from this | `src/commands/effects.rs` |
| `help` / no arguments | Print help / enter interactive mode | — | `src/main.rs` |

- **`--verify` is not the default.** The `install` signature takes `verify: bool`
  (`src/commands/install.rs`). Without the flag, `install` calls the driver's
  `install_endpoint` directly and runs no verification loop.
- **The CLI has no `rollback` subcommand.** Rollback is an App-side fallback:
  `rollback_install` (`vxapo-app/electron/ipc.mjs`) calls `vxapo-cli uninstall`.

`snapshot restore` semantics (driver `restore_snapshot_baseline` → `RestoreReport`):

- The CLI first uninstalls VxAPO through `uninstall_endpoint`. Inside a transaction it then
  restores only the 5 `FxProperties` slot occupancies: non-VxAPO third-party GUIDs from the
  baseline are written into slots that are currently empty. A failed write rolls the
  transaction back to the post-uninstall state.
- A slot currently occupied by another APO, or whose baseline records VxAPO's own CLSID, is
  left as is and recorded in `skipped_slots`. A slot whose baseline is empty and that is still
  empty is recorded in `empty_slots`. Slots actually written are recorded in
  `restored_slots`, and non-fatal warnings in `warnings`.
- The Child APOs info area is not rebuilt; `ProcessingModes` and config switches keep their
  post-uninstall state.
- The baseline file is kept for `snapshot diff`. Text output lists restored slots, empty
  slots, skipped slots and warnings, and notes that `install` returns the device to the
  installed state.
- Baseline slot text is parsed by the driver's `parse_snapshot_guid` (with or without
  braces; `(NoKey)` / `(NoValue)` keep sentinel semantics).

## 3 · Install and verification

`install --verify` runs these steps in order (`src/commands/install.rs`, `src/verify.rs`):

1. `require_admin()` fails the run when the process is not elevated.
2. `auto_register_driver()` locates `vxapo_driver.dll` next to the executable and registers
   the COM CLSID binding.
3. The CLI makes sure `config.toml` exists. When it is missing, the CLI writes the default
   config (exe-adjacent template or built-in template), so a passing verification leaves the
   device in its final usable state.
4. The verification loop runs: stop service → start service → `CoCreateInstance` →
   `GetMixFormat` → `Initialize` → `test_pipe` round trip.

`--progress-file <path>` writes the phase events as a JSON stream. For `install --verify`,
`emit_phase` emits the `admin` / `resolve` / `snapshot` / `register` / `config` / `verify`
phases. The App backend subscribes and shows progress.

Without `--verify`, `install` calls the driver's `install_endpoint`, then calls
`restart_audio_service_wait(10, 15)` for a whole-service restart and ensures `config.toml`
exists. The driver handles `DisableProtectedAudioDG`, the slot and `ProcessingModes` writes
inside `install_endpoint`.

## 4 · Interactive mode and language (`src/tui.rs` / `src/i18n.rs`)

Run the tool with no arguments to enter interactive mode. It asks for a language first, then
for a mode.

Subcommands default to Chinese. `--lang zh|en` or the `VXAPO_LANG` environment variable sets
the output language, and `--lang` takes precedence.

| Choice | Mode | Contents |
|---|---|---|
| `1` | Viewer | Enumerate endpoints and inspect slots, formats and enhancements |
| `2` | Driver | Install, uninstall, config and snapshot operations |
| `q` | — | Quit |

## 5 · Contract crate (`protocol/`)

This repository is a cargo workspace. The `protocol/` member depends on serde, serde_json and
ts-rs only, and **never on the driver**:

- Install and uninstall progress events: `InstallProgressEvent`, with six variants tagged by
  `event`.
- Stale records: `StaleInstall` / `StaleTargetState` / `StaleMatchedBy`. Migration report:
  `MigrationReport`.
- ts-rs generates the App-side types, so the two sides do not maintain separate copies.

The CLI emits progress events as typed values (`EventSink::emit` takes `impl Serialize`), and
byte-exact shape regression tests pin the output. The CLI maps stale JSON from driver types,
which keeps `protocol` free of driver dependencies.

## 6 · Boundaries with the Driver and App

| Item | Decided by | The CLI's role |
|---|---|---|
| Install mode and child-APO preservation policy | driver `install/selector` | Passes parameters through |
| Numeric bounds (gain `[-120,+48]`, band-count limit, NaN/inf) | driver | `config set` copies content verbatim. The driver clamps in memory only |
| Config model (`version=1` / `enabled` / `[meta]` / `[[effects]]`) | driver | `config convert` generates the current model |
| Legacy type names (`maximizer` / `leveler` / `auralenhancer` / `loudnesscorrection`) | driver parse time | No extra handling |
| Registry writes | driver transaction layer | Calls into it and never assembles slots itself; registry root and value names come from the driver facade (`VXAPO_REG_ROOT` / `DEVICE_TEST_PIPE_VALUE` / `clsid_inproc_server_path` / `audio_engine_apo_path`) |

The App never writes the registry directly. It always goes through the elevated CLI.

## 7 · Getting started

Prerequisites: Windows 8.1+ and a Rust (MSVC) toolchain. Device install and uninstall need
administrator rights.

```bash
cargo build --release                      # produces vxapo-cli.exe

vxapo-cli list                             # list devices (index or {GUID})
vxapo-cli install -d 0 --mode SfxEfx --verify   # install and verify
vxapo-cli snapshot diff -d 0               # inspect registry changes
vxapo-cli snapshot restore -d 0            # uninstall VxAPO and write third-party baseline slots back
vxapo-cli uninstall -d 0
```

## 8 · Tests

```bash
cargo test --workspace   # vxapo-cli 116 tests + vxapo-protocol 15 tests
cargo clippy --workspace --all-targets -- -D warnings   # expect exit 0
```

## 9 · Design references and acknowledgments

The install model (per-device APO slot registration, keeping the original APO as a child)
and the verification workflow reference the public practice of
[Equalizer APO](https://sourceforge.net/projects/equalizerapo/). This tool is an independent
implementation and contains no Equalizer APO code. Equalizer APO © Jonas Thedering, GPL-2.0.

## Documentation and license

- Project documentation: [`../vxapo-docs`](../vxapo-docs). CLI reference:
  [`../vxapo-docs/cli`](../vxapo-docs/cli).
- License: GPL-3.0-or-later (full text in [`LICENSE`](LICENSE)).
  Copyright (C) 2026 VxAPO. This program comes with **absolutely no warranty**; see
  sections 15 and 16 of GPL-3.0.
