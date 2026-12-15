# AGENTS.md — vxapo-cli

本文件面向在本仓库工作的**人**与 **AI**。核心只有一条：**格式不由人决定。**

---

## 0. 模块文件布局：`foo.rs` + `foo/` 并存

模块拆分采用 Rust 2018 模块布局：父模块根文件 `foo.rs` 与同名子目录 `foo/` 并存。

- 示例：`src/verify/mod.rs` 对应的写法是 `src/verify.rs` 加 `src/verify/` 子模块目录。
- 不使用 `mod.rs`；同一模块只保留一种布局，不混用 `foo.rs` 与 `foo/mod.rs`。
- 模块根文件负责子模块声明与 re-export，原有模块路径下的对外条目保持可见。
- 拆分重构不得删除原有模块文件另起 `mod.rs`；新增子模块直接落在同名子目录下。

---

## 1. 格式：`cargo fmt` 是唯一权威

- 风格配置在 `rustfmt.toml`（`style_edition = "2024"`、`newline_style = "Unix"`）。
  折行策略就是 rustfmt 默认值，**没有任何自定义 width 参数**——这是刻意的。
- 工具链钉在 `rust-toolchain.toml`（`channel = "1.100.0"`）。**不要**本地随意升级，见 §4。
- 本仓是 workspace 根，成员为 `protocol/`（包名 `vxapo-protocol`）。
- **不要手工微调格式**，也不要为局部观感引入新的格式化工具。

### 本仓库实测过的 rustfmt 行为（复审 diff 时不要误判为逻辑改动）

`cargo fmt` 除调整空白外，还会做这几类**等价**的机械改动：

1. **删除文件开头的 UTF-8 BOM**（U+FEFF）。
2. **补齐多行构造的尾随逗号**。
3. **重排 `use` 列表与 `mod` 声明**（按字典序）。
4. **给单表达式分支加/去花括号**（如 `=> expr` 展开成 `=> { expr }`）。
5. **给尾表达式补分号**（如 `else { return }` → `else { return; }`）。

---

## 2. ⚠️ 本仓最大陷阱：`cargo fmt --all` 会连带动别的仓库

本仓通过 **path 依赖**引用 `../vxapo-driver`：

```toml
vxapo-driver = { path = "../vxapo-driver" }
```

因此 **`cargo fmt --all` 会把 driver 的文件也一起格式化**。实测（2026-10）：

| 命令 | 总 hunk | 其中 driver 的文件 |
|---|---|---|
| `cargo fmt --all` | 589 | **445** |
| `cargo fmt -p vxapo-cli -p vxapo-protocol` | 141 | 0 |

后果：driver 的文件会出现在**本仓的提交**里，破坏仓库边界，
让 blame-ignore 与回滚都变复杂。

**所以本仓一律用显式 `-p`：**

```sh
cargo fmt -p vxapo-cli -p vxapo-protocol
cargo fmt -p vxapo-cli -p vxapo-protocol -- --check
```

`.githooks/pre-commit` 已按此写好。driver 的文件**只在 driver 仓库里改**。

---

## 3. 提交前：必须通过格式检查

```sh
cargo fmt -p vxapo-cli -p vxapo-protocol -- --check    # 退出码 0、无输出才算通过
```

**新克隆的机器必须先执行一次**（hook 不随 clone 传播）：

```sh
git config core.hooksPath .githooks
```

---

## 4. 纪律：fmt 提交必须纯净

**逻辑改动不得与格式化放进同一提交**——`.git-blame-ignore-revs` 依赖「这是纯格式化」
这一事实才能安全跳过。提交后把**完整** hash 追加进 `.git-blame-ignore-revs`，
并执行一次 `git config blame.ignoreRevsFile .git-blame-ignore-revs`。

---

## 5. 升级 rustc 的流程（**独立事件**）

1. 先单独完成升级并提交。
2. 升级后单独跑 `cargo fmt -p vxapo-cli -p vxapo-protocol`，若有变化：
   单独成 `style:` 提交 → 追加 hash 到 `.git-blame-ignore-revs` → 更新
   `rust-toolchain.toml`。
3. 无变化则只更新 `rust-toolchain.toml`。

> 三个 Rust 仓库钉同一版本，升级时 driver / cli / app 的 `rust-toolchain.toml` 要一起改。

---

## 6. 行尾与编辑器

- 行尾由 `.gitattributes` 统一为 **LF**（`*.cmd` / `*.bat` 例外）。
- `.editorconfig` 管非 Rust 文件；`.vscode/settings.json` 已入库（保存即格式化）。

---

## 7. 质量基线（改动前后都不得回退）

```sh
cargo test --workspace                              # vxapo-cli 116 passed + vxapo-protocol 15 passed; 0 failed
cargo fmt -p vxapo-cli -p vxapo-protocol -- --check # 退出码 0
cargo clippy --all-targets -- -D warnings           # 退出码 0
```

clippy 已清零，**不得回退**。
新代码不得新增告警。

---

## 8. 与 driver 的接口：只有 facade 可用

本仓通过 path 依赖 `../vxapo-driver`。**driver 的所有模块都是 `pub(crate)`**，
对外只经它 `src/lib.rs` 末尾的 facade（16 条 `pub use`，48 个对外条目）暴露。

**因此：`vxapo_driver::` 后面只能用 facade 登记过的条目。** 若需要某个还没导出的
driver 内部 API，正确做法是**在 driver 仓的 `lib.rs` 里登记**，而不是绕路
（driver 的 `lib.rs` 顶部明确要求「新增对外 API 时必须同时在此登记」）。

已登记的常用入口：`RegKey` / `RegValue`、`SlotValue` / `InstallMode` / `ChildApoKind`、
`EndpointInfo` / `EndpointState` / `Flow`、`InstallConfig`、
`effect_param_specs` / `EffectParamSpec` / `EffectSpec`、
`RestoreReport` / `restore_snapshot_baseline` / `parse_snapshot_guid`、
`install_endpoint` / `uninstall_endpoint` / `migrate_install` / `write_install_config`、
`VXAPO_REG_ROOT` / `DEVICE_TEST_PIPE_VALUE` / `clsid_inproc_server_path` /
`audio_engine_apo_path`、
注册表与服务生命周期的一组函数（`stop_audio_service`、
`restart_audio_service_wait`、`ensure_audio_service_running`、
`start_audio_service_with_dependents`、`stop_audio_service_with_dependents`、
`wait_for_audiodg_exit`）、`guid_to_string`、`VxApoError`。

**CLI 使用 driver 常量与路径函数**：注册表根与值名不另写字符串字面量：
`VXAPO_REG_ROOT`（`SOFTWARE\VxAPO`）、`DEVICE_TEST_PIPE_VALUE`（`DeviceTestPipeName`）
供 `verify/pipe_reg.rs` 与 `commands/admin.rs` 使用；`clsid_inproc_server_path` /
`audio_engine_apo_path` 供 `commands/register.rs` 拼 CLSID 注册表路径。

**`snapshot restore` 走 driver 原语**：CLI 只负责读取基线文件、解析槽位文本与渲染报告；
卸载与槽位写回由 `restore_snapshot_baseline` 完成并返回 `RestoreReport`
（`restored_slots` / `empty_slots` / `skipped_slots` / `warnings`）。恢复范围仅限
`FxProperties` 的 5 个槽位占用：先卸载 VxAPO，再把基线中非 VxAPO 的第三方 GUID 写入
当前为空的槽位；第三方占用或基线为 VxAPO 槽位时跳过，不重建 Child APOs 信息区，基线保留。

> **注意区分同名函数**：整服重启是 `restart_audio_service_wait(stop_secs, start_secs)`。
> driver 内部另有一个无参数的 `restart_audio_service`，它是 `#[cfg(test)]` 且已废弃删除——
> **不要**在 cli 里引用它。

### 依赖方向与格式化边界（**本仓最大的坑**）

由于是 path 依赖，`cargo fmt --all` 会**连带格式化 driver 的文件**（实测 589 个 hunk 中
有 445 个属 driver）。故本仓一律用显式 `-p`，见 §2。

## 9. 注释写作纪律

**注释只描述「现在是什么、为什么这样」，不描述「改过什么」。**

### 禁止

| 类别 | 例子 | 原因 |
|---|---|---|
| 修改过程 | 「改由 X 承载」「原样搬出」「踩过」「原来是 A，现改为 B」 | 属于提交信息，代码里是噪音 |
| 外部编号 | 「决策 4 阶段 A」「第 3 批」「Step 2」「规范 4.7」 | 编号无指向性；规范本身由代码反推而来，引用它构成循环论证 |
| 否定句式 | 「不能按窗口中心算」「无需提权」「不要用 X」 | 优先正向书面陈述 |
| 破折号 | 「……——……」 | 用句号或逗号断句 |
| 空话开场 | 「需要注意的是：」「说明：」 | 无信息量 |

### 改写示例

```
✗ ① 释放模块映像——taskkill 后 audiodg 才会卸载 vxapo_driver.dll，
✓ ① 释放模块映像：taskkill 后 audiodg 才会卸载 vxapo_driver.dll，

✗ 纯注册表写入（覆盖安装天然安全，无需先 uninstall）。
✓ 纯注册表写入（覆盖安装天然安全，可直接执行）。
```

### 例外

- 性能数据、约束说明（「必须…否则…」）保留。
- 分隔线与 `protocol/bindings/` 下的生成文件跳过检查。

### 检查

```sh
node scripts/check-comments.mjs .
```

退出码 1 表示有违规。pre-commit 钩子会自动执行。
