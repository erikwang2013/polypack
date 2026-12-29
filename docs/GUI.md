# PolyPack 原生桌面应用

> 状态：Linux GTK4 客户端已完成源码交付；macOS SwiftUI 为 P1 脚手架（本环境未编译验证）；Windows 原生客户端尚未开始。完整设计见 [plans/2026-12-29-polypack-desktop-app-design.md](../plans/2026-12-29-polypack-desktop-app-design.md)。
> 旧版只读 Tauri 控制台（`app/`）仍暂时保留但已弃用，计划在 P6 移除；本文档已改写为原生桌面应用指南。

## 1. 概述

PolyPack 桌面端采用**原生三平台架构**：macOS 使用 SwiftUI + AppKit，Windows 使用 WinUI 3（C# / .NET 8），Linux 使用 GTK4（4.18+）+ libadwaita（1.5+）的 Rust 客户端。三端都不嵌入 WebView，也不使用 Electron / Tauri / Flutter / Qt 等跨平台 UI 框架。

三端共享的是引擎契约、文案与测试夹具，而不是 UI 运行时：共享层位于 `apps/shared/`，定义 sidecar JSONL 协议、稳定错误码、306 条中英 UI 文案源与事件流样本。界面调用随应用打包的 `polypack` CLI 作为 sidecar，以 `--json` 运行并逐行解析事件，因此三端行为与 CLI 完全一致。

- **单一真源**：`polypack.toml`、`.polypack/` 布局、构建历史 JSONL、发布回执与 CLI 同源；
- **参数数组不经过 shell**：所有 sidecar 调用以 argv 数组直接启动；
- **只增不改**：为图形化补齐的 `--json` 事件与命令（如 `config validate`、`init --name/--version/--target`、`doctor --config`）只新增字段与命令，不破坏既有 CLI 契约；
- **诚实状态**：跳过、降级与未实现功能显式标注原因或占位说明，不把失败显示成成功。

## 2. 实现状态

| 客户端 | 技术栈 | 当前状态 |
| --- | --- | --- |
| Linux（`apps/linux`） | Rust edition 2024 + GTK4 v4_18 + libadwaita v1_5 | 已完成：15 个页面 + 引导 / 新建向导 / 任务坞 / 命令面板 / 保注释配置编辑；310 项测试、clippy 与密钥扫描通过；可从源码构建，尚未纳入 Release 安装器 |
| macOS（`apps/macos`） | Swift 5.9 + SwiftUI / AppKit，SwiftPM，macOS 13+ | P1 脚手架：87 个文件、15 个 XCTest 测试文件与已提交的共享文案资源；本环境无 Swift / Xcode 工具链，**未编译、未运行测试、未打包** |
| Windows（计划中） | C# .NET 8 + WinUI 3 | 尚未开始：仅设计文档，无源码 |
| 旧版 `app/` | Tauri v2 + 静态前端 | 已弃用但暂时保留：只读构建历史控制台；现有 CI gui 作业仍测试它；计划 P6 移除 |
| 共享契约（`apps/shared/`） | JSON / JSONL / Markdown | 已交付：sidecar 协议、错误码、306 条文案源与生成器、8 份事件夹具 |

## 3. 共享 sidecar 契约

`apps/shared/` 是三端与 CLI 之间的机器可读契约，CLI 事件形态以 `crates/` 源码为准：

| 文件 | 作用 |
| --- | --- |
| `sidecar-protocol.md` | 进程启动、参数向量、环境变量合并、stdout JSONL / stderr 尾部、退出码、取消与进程树约定 |
| `error-codes.json` | 全部稳定错误码的中英标题与修复动作词表，三端共用同一张表 |
| `ui-strings.json` | 306 条中英 UI 文案唯一源；`tools/gen-ui-strings.mjs` 生成三端资源（macOS `.xcstrings`、Windows `.resw`、Linux `strings.json`） |
| `fixtures/*.jsonl` | 六份 `BuildEvent` 流样本（成功 / 警告 / 失败 / 取消 / 缓存命中 / 跳过）与 `init.jsonl`、`config_validate.jsonl` 命令事件样本 |

CLI 侧配套的 `--json` 增补包括：`polypack config validate --json`、`init --name/--version/--target`、`doctor --config`，以及更丰富的 JSON 事件（`skipped`、`farm-worker`、`preview-plan`、`scan` 的 `hook`、`retry` 的摘要、`publish` 提交与告警、`release` 的 `kind`、`update` 的 `versioned_signature`，`BuildEvent` 可选 `target` / `message` / `branch` 字段）。

## 4. Linux 客户端（GTK4 / libadwaita）

### 4.1 构建前置

需要 Rust 1.99+（edition 2024）与 pkg-config；系统需提供 GTK >= 4.18 与 libadwaita >= 1.5 的开发包（crate 启用了 `gtk4/v4_18` 与 `libadwaita/v1_5` 特性）。例如 Fedora / Arch 等较新的发行版：`gtk4-devel libadwaita-devel`（Fedora）或 `gtk4 libadwaita`（Arch），并安装 `pkg-config`；Debian / Ubuntu 需使用已提供 GTK 4.18 与 libadwaita 1.5 的较新版本。

### 4.2 构建与测试

```bash
cargo build --release --manifest-path apps/linux/Cargo.toml
cargo test --manifest-path apps/linux/Cargo.toml   # 310 项测试
```

`apps/linux` 是独立 Cargo workspace（包名 `polypack-gui-gtk`），不参与根 workspace 的 `crates/*` 构建；服务层不依赖显示服务器，可在无图形会话的机器上运行测试。

### 4.3 运行与 sidecar 定位

```bash
POLYPACK_BIN=/path/to/polypack ./apps/linux/target/release/polypack-gui-gtk
```

设置 `POLYPACK_BIN` 且其指向非空文件时优先使用该 CLI，否则按打包布局查找：AppImage 的 `$APPDIR/usr/lib/polypack/polypack`、`/usr/lib/polypack/polypack`、可执行文件相对的 `../lib/polypack/polypack` 与 `/opt/polypack/bin/polypack`；仅在 debug 构建中回退到仓库 `target/debug/polypack`。release 构建不包含该开发回退。

### 4.4 设置与日志

- 设置在 `${XDG_CONFIG_HOME:-~/.config}/polypack-app/settings.json`，原子写入且权限 0600，只存非机密项（语言、外观、窗口尺寸、最近项目、PATH 补全、工具路径与非机密环境覆盖），绝不存凭据；
- 应用日志在 `${XDG_STATE_HOME:-~/.local/state}/polypack-app/logs/app.log`，权限 0600，超过 1 MiB 轮转到 `.1`；日志与导出的诊断包在写入前剥离家目录 / 工程绝对路径并清洗疑似机密值。

### 4.5 页面与功能

| 页面 | 能力与对应 CLI |
| --- | --- |
| 首页 | 最近项目、环境健康摘要、最近构建、首次引导入口（`doctor` / `history`） |
| 项目 | 表单与原始 TOML 双模式查看编辑；保注释 `toml_edit` 补丁、保存前经 sidecar `config validate` 校验后原子替换；工作区成员与目标格式（`polypack.toml`） |
| 构建 | 目标选择、简单 / 高级模式、阶段进度、事件流、产物卡片、失败诊断与独立重签（`build` / `retry --from sign`） |
| 校验与 SBOM | 一键校验、可复现比对、生成 SBOM、跳过原因展示（`verify` / `verify --reproducible` / `verify --sbom`） |
| 桥接 | 生成 Kotlin / Swift / napi 绑定、Android AAR、HarmonyOS NAPI 与 wasm 出口（`bridge generate\|aar\|ohos\|wasm`） |
| 签名与凭据 | 9 个内置签名档案与发布档案列表、钥匙串新增 / 测试 / 删除、Vault 设置、目标签名就绪矩阵 |
| 商店提审 | 渠道与材料、元数据编辑与只校验、dry-run / 提交、告警与回执历史（`publish` / `retry --from publish`） |
| 仓库与 OTA | 自托管仓库发布、OTA 清单生成 / 校验、版本副本浏览与原子回滚（`release` / `update manifest\|check`） |
| 部署（LINE LIFF） | 校验配置与静态目录并展示 Console 人工步骤（`deploy line-liff`） |
| 插件 | 授权编辑、签名索引安装 / 搜索、脚手架 / 检查 / 摘要、项目内启用与停用（`plugin new\|check\|digest\|add\|search`） |
| 目标浏览器 | 49 目标全表，按 tier / headless / 宿主 / 就绪筛选（`targets`） |
| 农场 | 本机 worker 服务与向农场目录投递任务（`farm worker` / `farm submit`） |
| 工具箱 | 环境体检、密钥扫描、开发预览、设备预览干跑、清理与存储总览（`doctor` / `scan` / `dev` / `preview` / `clean`） |
| 历史 | 目标矩阵 + 单目标最近构建详情、自动刷新与筛选（`history`） |
| 设置 | 外观、语言、模式、默认 profile、窗口恢复、更新指引、环境变量 / 工具路径、诊断导出与关于 |

全局组件包括首次启动四步引导、新建项目向导、底部任务坞（跨页面显示运行中任务与最近日志，可逐个或全部停止）、命令面板（`Ctrl+K` 跳转页面与动作）与快捷键速查（`Ctrl+1..9` 切页等）。全局任务闸门保证同一时刻只有一个长任务运行，过期结果按请求序号与工程代次丢弃。

## 5. macOS 客户端（SwiftUI P1 脚手架）

### 5.1 构建与资源

在 macOS 13+ 与 Swift 5.9 / SwiftPM 工具链上执行 `cd apps/macos && swift build`（测试为 `swift test`）。资源已提交在 `Sources/PolyPack/Resources/`（`Localizable.xcstrings`、`error-codes.json`、`ui-strings.json`）；若共享文案变更，在仓库根运行 `node tools/gen-ui-strings.mjs <out-dir>`，把生成的 `macos/Localizable.xcstrings` 同步到 `Sources/PolyPack/Resources/Localizable.xcstrings` 后再构建。**本仓库当前环境没有 Swift / Xcode 工具链，项目尚未编译或运行测试，首次构建可能需要修补小问题。**

### 5.2 Sidecar 定位与占位项

sidecar 依次查找 `POLYPACK_BIN`、应用包内 `Contents/Helpers/polypack`、相对可执行文件的 `../Helpers/polypack`，以及 DEBUG 构建中仓库的 `target/debug/polypack`。设置存于 `~/Library/Application Support/com.polypack.app/settings.json`（0600）；凭据只进系统钥匙串（service `polypack`）。

已知占位项：项目配置为只读展示，表单编辑与写回未实现；发布页的元数据编辑 / 告警面板与回执浏览为占位说明；仓库与 OTA 页不管理版本副本、已发布列表与回滚；插件授权编辑与项目内启用 / 移除为占位说明；部署页不单独渲染图形化步骤列表，Console 步骤显示在运行输出事件中。

## 6. 安全模型

- **不经过 shell**：sidecar 以参数数组直接 `exec`，绝不拼接 shell 字符串；工作目录显式校验；
- **最小环境**：子进程调用 `env_clear()` 后仅注入基线白名单（`PATH`、`HOME`、`TMPDIR`、`LANG` / `LC_*`、`XDG_*`、显示与桌面会话变量等），再加设置中的非机密覆盖与任务级临时变量；
- **机密只在系统钥匙串**：凭据值只存操作系统钥匙串（service 固定 `polypack`，account 为档案名，Linux 为 Secret Service），设置文件、界面与日志均不保存或回显机密；
- **发布凭据按需注入**：`publish` 所需凭据从钥匙串读取后仅经子进程环境变量注入（如 `POLYPACK_WECHAT_CRED`），不出现在 argv；
- **设置与日志过滤**：疑似机密的环境变量键与加载器 / 函数类危险键（如 `LD_*`、`DYLD_*`、`BASH_FUNC_*`）被设置校验拒绝；日志、诊断与报错先脱敏；
- **路径脱敏**：历史产物只能显示工程内相对路径，工程外路径、`..` 越界与符号链接逃逸显示为脱敏值；
- **进程组取消与关窗清理**：取消或超时向整个进程组发 `SIGTERM` 再 `SIGKILL`，子进程退出后清理残留孙进程；关窗前若有任务运行或未保存修改会确认并统一取消；
- **原子写入**：设置、配置与回执更新采用同目录 0600 临时文件 → fsync → rename → fsync 父目录，避免截断与半写。

## 7. 凭证支持矩阵

| 凭据 / 档案 | GUI 可直接写入钥匙串 | 生效来源 | 说明 |
| --- | --- | --- | --- |
| Android 密钥库（`android-keystore`） | 是 | 钥匙串（build 签名） | 密钥库文件 base64 + 库口令 + 别名 + 密钥口令 |
| HarmonyOS（`harmonyos-hap-sign`） | 是 | 钥匙串（build 签名） | 额外包含应用证书链与已签名 Profile 文件 |
| 仓库 GPG（`linux-repo-gpg` 等） | 是 | 钥匙串 / env / Vault | `release` 与 `update` 支持三种引用；私钥 + 口令 + 可选指纹 |
| 插件信任根（`plugin-trust-root`） | 是 | 钥匙串 / env / Vault | ASCII-armor 或二进制公钥；索引与吊销信任根须独立密钥 |
| 发布凭据（`publish-wechat` / `publish-alipay` / `publish-douyin`） | 是 | 钥匙串 → 子进程 env | 界面只显示引用名；提交时注入 sidecar 环境变量 |
| Vault（`vault-token`） | 是（单独设置项） | 钥匙串 → 子进程 env | `VAULT_ADDR` / `VAULT_CACERT` 为非机密设置；token 存钥匙串 |
| Apple 公证（`apple-codesign`） | 否（仅引导） | CLI 外部凭据 | 只展示 `xcrun notarytool store-credentials` 步骤，不保存 Apple ID 密码 |
| 其他签名档案（`windows-authenticode` / `tizen-author`） | 只读状态 | CLI 外部 / 平台侧 | 界面显示就绪状态与归属说明，不提供假开关 |

## 8. 已知限制与缺口

- macOS 客户端仅为 P1 脚手架：未编译、未运行 XCTest、未做应用包组装 / 签名 / 公证，且存在上一节所列占位页；不要声称 macOS 应用已发布或已验证；
- Windows 原生客户端尚未开始，仅有设计文档；
- Linux 客户端尚未纳入 Release 安装器（deb / rpm / AppImage），当前只能从源码构建运行；安装器打包、签名与生态集成（原生更新通道等）留待后续阶段；
- 旧版 Tauri `app/` 仍保留只读构建历史功能，计划在三端 parity 完成后的 P6 移除；
- Linux 端没有无头 GTK 交互点击测试，仅有服务层单元 / 集成测试与 X11 短时冒烟；真实桌面会话下的逐页点击验证仍需人工完成。

## 9. 测试与验证披露

- Linux：310 项测试（服务层、参数构建、事件状态机、配置编辑、凭证载荷、发布 / 回执、OTA 回滚、任务闸门与过期结果防护）、`cargo clippy --all-targets -- -D warnings` 与密钥扫描均在本环境通过；构建与测试不依赖图形会话；
- macOS：15 个 XCTest 文件已编写（夹具驱动状态机、参数构建、解析器、设置清洗、凭证载荷、密钥脱敏、i18n 键覆盖等），但**本环境无 Swift / Xcode 工具链，未编译、未运行**，首次执行 `swift build` / `swift test` 时预期需要修正；
- 共享契约：`apps/shared/` 夹具与文案由 `node --test tools/test/*.test.mjs` 覆盖，`tools/gen-ui-strings.mjs` 生成结果校验 schema 与中英文非空；
- CLI：新增的 `--json` 命令与事件由 `crates/polypack-cli/tests/` 中的 JSON 失败与配置校验测试覆盖。

---

© 2026 erik · https://erik.xyz
