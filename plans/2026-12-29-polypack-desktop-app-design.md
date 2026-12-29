# PolyPack 三端原生桌面应用设计（macOS / Windows / Linux）

> 状态：设计稿（2026-12-29）。关系：取代 `docs/GUI.md` 的只读构建历史视图；现有 `app/`（Tauri）弃用，功能迁入三端原生客户端后删除。
> 目标读者：交互设计、macOS（Swift）/ Windows（C#/WinUI 3）/ Linux（Rust/GTK 4）客户端开发、CI / 发布工程。

## 1. 为什么做

现在安装与使用都是命令：

- 安装：`curl … install.sh | bash`、`dpkg -i`、`msiexec`、`installer -pkg`；官网下载页给的是命令行安装包。
- 使用：`polypack.toml` + 18 个子命令（`init` / `doctor` / `build` / `verify` / `bridge` / `publish` / `release` / `plugin` / `farm` / `preview` / `scan` / `deploy` / `update` …）+ 49 个目标 + 凭据引用（keyring / Vault / env），对非命令行用户是术语墙。
- 现有 `app/` 只是 Tauri 的只读「构建历史矩阵」页，手输工程根目录，不产出安装包（`bundle.active=false`）。

**要做成的样子：** 用户从官网下载三端任选其一 → 双击安装 → 打开就是完整可用的原生应用；不打开终端，10 分钟内完成「新建示例 / 打开项目 → 选目标 → 一键构建 → 在文件夹里看到产物」；任何失败都用人话说明并给出可点的下一步。

**成功标准**

| 维度 | 标准 |
| --- | --- |
| 首次启动 | 自动识别语言；一屏说清「现在能做什么」；不需要登录、不需要先装 CLI |
| 零终端 | 常见路径（新建、配置、构建、校验、SBOM、发布、插件、清理、升级）全程可点 |
| 纯粹原生 | 三端 UI 与系统集成全部使用平台原生栈；不嵌 WebView、不用 Electron / Tauri / Flutter / Qt 等跨平台 UI 框架 |
| 不假绿 | SKIP / 降级 / 未签名 显式标注原因与影响；不把失败显示成成功 |
| 与 CLI 同源 | 同一份 `polypack.toml`、`.polypack/` 布局、历史 JSONL、发布回执；同输入结果一致 |
| 安全 | 凭据只进系统钥匙串 / 环境变量 / Vault；界面不回显、不落日志；更新必须验签 |

**非目标（本期不做）**：新打包引擎或新目标；账号 / 云同步 / 多人协作；远程农场调度 UI（仅本地 worker 启停）；移动端 App；自动下载安装全部平台 SDK（只做探测 + 引导 + 重新检测）；完整 IDE / 代码编辑器。

**反目标（出现即失败）**：把 `Command not found` 原样甩给用户；放了点不动的假按钮；基本流程必须开终端；三端交互不一致；界面里出现明文密码 / 密钥。

## 2. 设计原则（傻瓜式十条）

1. **一条主路径**：首页永远只有一个主按钮（「新建项目」或「继续构建」），其余操作退到次级。
2. **默认值即答案**：包名、版本、标识符、目标列表全部预填；不改任何配置也能出第一个包。
3. **渐进披露**：「简单模式」隐藏 `profile` / 格式覆盖 / `[budget]` / `[retention]` / 原始 TOML / 农场；「高级模式」才出现，并显示与 CLI 等价的命令（可复制）。
4. **术语就地解释**：目标、宿主、SKIP、凭据引用、摘要（digest）、可复现构建，每个术语旁有「是什么？」折叠说明。
5. **错误带动作**：每个错误卡 = 一句人话 + 错误码 + 修复提示 + 按钮（重试 / 去修 / 复制诊断 / 打开文档）。
6. **状态诚实**：已就绪 / 运行中 / 跳过（原因）/ 告警 / 失败 五态齐全；跳过不是成功，灰色 + 原因可展开。
7. **可中断可恢复**：构建可取消；签名 / 校验 / 发布可重试；幂等操作明确写「重跑不会重复提交」。
8. **操作有回执**：每次构建落历史；产物给「在文件夹中显示」「复制路径」「复制摘要」。
9. **安全默认**：凭据走系统钥匙串；插件授权逐项展示并用中文解释；外部链接走系统浏览器；自动更新验签失败即拒绝。
10. **键盘可达、读屏可用**：所有功能可键盘完成；状态不只靠颜色；支持减少动效与缩放。

## 3. 技术路线（先定的大项）

**原则：界面与系统集成全部用各平台原生栈，不引入 Electron / Tauri / Flutter / Qt 等跨平台 UI 框架，也不嵌 WebView。** 三端共享的是引擎契约、文案与验收规范，不是 UI 运行时。

| 决定 | 选择 | 理由 |
| --- | --- | --- |
| macOS 客户端 | Swift 5.9+ + SwiftUI（AppKit 补齐菜单 / 面板 / 通知），macOS 13+，Universal | 原生控件、系统外观、VoiceOver；包小、启动快 |
| Windows 客户端 | C# .NET 8 + WinUI 3（Windows App SDK），Windows 10 1809+ | 原生 Fluent 控件、Mica、贴靠布局、高对比模式；不需要 WebView2 |
| Linux 客户端 | Rust（edition 2024）+ GTK 4 + libadwaita（gtk4-rs / libadwaita-rs） | GNOME 原生栈；与仓库同语言，可用同一 `keyring` crate 交叉测试 |
| 引擎接入 | 三端都随包内置 `polypack` CLI，作为 sidecar 以 `--json` 运行并逐行读事件；只读/检查类缺口按「只增不改」补 `--json` | 语言无关的单一真源：三端行为与 CLI 完全一致，不重写 49 目标流水线；取消 = 结束子进程 |
| 共享层 | `apps/shared/`：sidecar JSONL 契约、事件/错误码夹具、错误码→中英标题表、UI 文案唯一源（生成三端资源） | 三份 UI 代码，但只有一份契约、一份文案；夹具测试三端同跑 |
| 现有 `app/`（Tauri） | 弃用：历史页功能迁入原生客户端并完成三端 parity 后删除 `app/` 与 Tauri 依赖；重写 `docs/GUI*.md` | 不维护第二套 WebView 壳 |
| 凭据写入 | 各平台原生钥匙串 API，条目布局与 CLI `keyring` crate 对齐；Linux 直接复用 `keyring` crate | CLI 目前只读凭据；图形化导入必须能安全写入，不能要求用户背 base64(JSON) |
| 打包 | macOS DMG（Universal，Developer ID + 公证）；Windows per-user MSI（无 UAC）；Linux deb / rpm（AppImage 次要；Flatpak 暂缓） | 平台原生安装心智；Flatpak 沙箱与「调用宿主工具链」冲突，见 §7 |
| 更新 | macOS Sparkle 2（EdDSA 签名 appcast）；Windows 内置验签更新器读签名清单装新 MSI；Linux apt/dnf 自托管仓库（AppImage 可选内置更新） | 各平台原生更新方式；签名校验失败即拒绝 |

## 4. 信息架构与页面清单

单窗口：左侧导航 + 顶部项目切换条 + 主内容区 + 底部任务坞（Task Dock，跨页面显示运行中的构建）。首次启动不显示侧栏，进入 4 步引导。三端页面与交互一致，控件外观用各自平台原生控件。

| 导航 | 页面 | 做什么 | 对应 CLI |
| --- | --- | --- | --- |
| 工作台 | 首页 | 最近项目、快速动作、环境健康摘要、最近构建 | `doctor` / `history` 摘要 |
| 工作台 | 项目 | 包信息 / UI（含 theme_color）/ 核心 / 目标（含 `[targets.*].format`）/ `[publish].stores` / 预算 / 保留；工作区成员；高级模式可看改原始 TOML | `polypack.toml` 读写 + 校验 |
| 构建 | **构建**（默认页） | 目标选择、一键构建、阶段进度、事件流、产物卡片 | `build`（`--profile` / `--target` / `--workspace --app`） |
| 构建 | 校验与 SBOM | 一键校验、可复现比对、生成 SBOM | `verify` / `verify --reproducible` / `verify --sbom` |
| 构建 | 桥接 | 生成 Kotlin / Swift / napi 绑定、Android AAR、HarmonyOS NAPI 模块、wasm 出口 | `bridge generate\|aar\|ohos\|wasm` |
| 签名 | 签名与凭据 | 凭据档案列表、新增/测试/删除、目标签名就绪状态 | `polypack-sign`（经 build/retry 使用） |
| 发布 | 商店提审 | 渠道选择、材料填写、dry-run、提交、回执时间线 | `publish` / `retry --from publish` |
| 发布 | 仓库与 OTA | 自托管仓库（deb/rpm/pkg/pkgsrc）、OTA 清单生成与校验 | `release` / `update manifest\|check` |
| 发布 | 部署（LINE LIFF） | 校验配置与静态目录，输出 Console 人工步骤（dry-run，不触网） | `deploy line-liff` |
| 扩展 | 插件 | 已装插件与授权编辑、签名索引安装/搜索、脚手架/检查/摘要 | `plugin new\|check\|digest\|add\|search` |
| 扩展 | 目标浏览器 | 49 目标全表：按 tier / headless / 宿主 / 就绪筛选，看格式 / 校验器 / 探测依赖 | `targets` |
| 扩展 | 农场 | 本机 worker 服务 + 向农场目录投递任务（worker / submit） | `farm worker` / `farm submit` |
| 扩展 | 工具箱 | 环境体检、密钥扫描、开发预览、设备预览（dry-run）、清理、应用日志 | `doctor` / `scan` / `dev` / `preview` / `clean` |
| 记录 | 历史 | 现有目标矩阵 + 详情（迁入本应用，增加筛选与自动刷新） | `history` |
| 设置 | 设置 / 关于 | 外观、语言、模式、默认 profile、更新、诊断导出、应用日志、**环境与工具路径** | — |

全局组件：命令面板（`⌘K` / `Ctrl+K`：跳转页面、切换项目、运行动作）、任务坞（收起 48 px / 展开显示阶段与日志）、浅提示（不承载错误）、诊断抽屉（可复制、可导出脱敏包）。

## 5. 核心旅程与线框

### 5.1 安装与首次启动（引导 4 步，可跳过）

安装包本身不要求终端：macOS 拖入 Applications；Windows 向导下一步（无需管理员）；Linux 双击 deb/rpm 或软件中心安装。首次启动：

```
┌──────────────────────────── PolyPack ─────────────────────────────┐
│                                                                    │
│        把同一份代码，打包送到手机、桌面、电视和手表。              │
│        [ 简体中文 ▾ ]                         [ 开始设置 ]         │
│                                                                    │
│        ① 环境检查  ─────  ② 项目  ─────  ③ 选目标  ─────  ④ 完成  │
└────────────────────────────────────────────────────────────────────┘
```

- **① 环境检查**：直接跑探测矩阵（`rust` / `android-sdk` / `android-ndk` / `harmonyos-sdk` / `xcode` / `msvc` / `emsdk` / `qnx-sdp` + 按需 `node` / `vite` / `java`）。
  - 每行：状态图标 + 名称 + 版本（已就绪 vX / 未找到 / 可选）+ 「这是什么？」。
  - 缺失项只给引导，不偷偷装：显示「复制安装命令」「打开官网」「重新检测」；写成「不影响 Web 目标，可以继续」。
  - 底部主按钮永远是「继续」；环境不完整也可继续（按目标定可达性）。
- **② 项目**：三张大卡片：`新建示例应用`（来自内嵌模板，默认选中）/ `打开已有工程`（系统文件夹选择器）/ `新建 watchOS 伴生模板`（标注实验）。也可把文件夹拖进窗口。选中目录里没有 `polypack.toml` 时给出空状态：`在此新建项目` / `选择其他文件夹` / `打开配置文件…`，不报冷冰冰的「读取失败」。
- **③ 选目标**：按当前宿主与就绪状态给 2–3 个推荐（如 macOS 推荐 macOS/Web；Linux 推荐 Linux/Web）；每个目标一句人话（「Web：生成可直接托管的静态站点」）。默认勾选推荐项。
- **④ 完成**：显示「将生成的产物放到哪里」，主按钮「开始第一次构建」。构建成功后展示产物卡片与「在文件夹中显示」。

### 5.2 新建项目向导（约 1 分钟）

字段只问必需的：模板（全栈示例 / watchOS 实验）、应用名、保存位置（原生目录选择器）、版本（默认 `0.1.0`）。标识符由名称自动派生（`com.polypack.<kebab>` 规则），右侧实时预览 `polypack.toml` 摘要；高级模式可展开完整字段。目标目录已有同名模板文件时弹出冲突清单（「覆盖已有文件」= `init --force`，默认不覆盖并让用户改目录）。生成后列出创建的文件，按钮「进入项目」。

### 5.3 构建页（核心页面）

```
┌ 项目: Pax Notes ▾   [ 构建 ]  [ 校验 ]  [ 发布 ]  ────────────────┐
│                                                                    │
│  要打包到哪些平台？                        模式: [ 简单 ] 高级    │
│                                                                    │
│  推荐（本机可直接构建）                                            │
│  [✓] Web   静态站点      就绪                                      │
│  [✓] Linux AppImage/deb  就绪（图标已派生）                        │
│                                                                    │
│  更多目标 ▾   移动端（Android / iOS / HarmonyOS）…                 │
│  [ ] Android AAB/APK   需 Android SDK；缺 aapt2  → 去安装引导      │
│  [ ] Tizen TV          需商城签名（平台侧）——可构建，不可自动上架  │
│                                                                    │
│  ┌────────────────────────────────────────────────────────────┐    │
│  │   [ 构建 2 个目标 ]       简单模式：默认配置，无需选项      │    │
│  └────────────────────────────────────────────────────────────┘    │
│                                                                    │
│  本次构建 · 运行中 00:12                             [ 取消 ]      │
│  计划 ✓ ── 探测 ✓ ── 编译 ● ── UI 打包 ✓ ── 打包 ○ ── 校验 ○      │
│  ▸ 事件流  00:11 Compiled pax-core (x86_64-unknown-linux-gnu)      │
│  ▸ 事件流  00:12 Cached hit: bundle (key 3f9a…)                     │
└────────────────────────────────────────────────────────────────────┘
```

- **目标选择**：只展示内建 49 目标 + 已配置插件目标；按推荐 / 其他分组；不可达目标不隐藏，置灰并写明原因（「需要 macOS 宿主」「需商城授权」）。插件目标带「第三方」标。提供「选择全部可达目标」快捷动作（等价 `--target all`），并在下方列出被排除目标及原因（与 `planned` 事件 `excluded` 同源）。
- **构建运行**：底部任务坞 + 页面内步骤条；事件流来自 sidecar 的 JSON Lines，按阶段归并，默认只显示阶段与告警，展开看全量日志。
- **结果**：每目标一张结果卡：状态（成功 / 警告 / 失败 / 跳过）、产物路径、大小、摘要（可复制）、耗时、缓存命中；按钮：在文件夹中显示 / 复制路径 / 复制摘要 / 重试（`retry --from sign|verify` 对应场景）/ 查看日志 / 保存日志到文件。
- **失败**：诊断卡：`E_COMPILE_0001` + 人话摘要 + 修复提示 + 展开的 stderr 尾部 + 按钮（重试 / 打开工程配置 / 复制诊断 / 查看文档）。
- **关闭保护**：构建中关窗弹确认（「构建仍在运行，要取消并退出吗？」）；完成后系统通知。
- **简单 vs 高级**：高级模式额外显示 profile（local/ci）、每目标格式覆盖（如 linux 选 deb/AppImage/rpm/flatpak/snap；保存时写入 `[targets.<id>].format`，与 CLI 同一真值源）、体积预算、保留策略、「等效命令」复制按钮，以及「独立重签」（`retry --from sign`：指定未签名 APK 与输出路径）。

### 5.4 签名与凭据

- 列表按目标档案分组（`apple-codesign`、`android-release`、`harmony-release`、`tizen-author`、`openbsd-signify`、`plugin-trust-root`…），每行显示**生效来源**与状态（可用 / 未配置 / 无法读取）。
- **凭据来源按命令生效（与 CLI 实现一致）**：
  - `build` 的签名阶段固定从系统钥匙串解析目标签名档案（条目名 = 档案名；`JobSpec.secrets` 的 source 固定为 Keyring）——env / Vault 不参与 build 签名；
  - 发布提审 `publish` 只接受 `env:` 引用（App 从钥匙串读出并注入子进程环境变量，界面显示引用名）；
  - 仓库发布 `release`、OTA `update` 签名 / 验签、插件信任根支持 `env:` / `keyring:` / `vault:`（缺省 keyring）；
  - 重签 `retry --from sign`（当前仅 Android）可用 `--credential` 覆盖为 env / keyring / vault。
  因此界面按操作只提供该命令支持的来源选项；对只配了 env / Vault 的档案，build 页面明确提示「构建签名需要把该凭据导入系统钥匙串」（附一键导入向导），不提供假的「从 env 签名」开关。
- **可直接写入的凭据类型（原生钥匙串）**：
  - Android：密钥库文件 + 库口令 + 别名 + 密钥口令 → base64(JSON) 载荷写钥匙串；
  - HarmonyOS：额外应用证书链与已签名 Profile 文件；
  - GPG 仓库/插件签名：私钥（`gpg --export-secret-keys` 文件）+ 口令 + 可选指纹；
  - 插件信任根：公钥（ASCII-armor / 二进制）写公钥载荷；
  - 发布凭据（微信 / 支付宝 / 抖音）：appid / secret / 私钥 / access_token 写入钥匙串，提交时由 App 读钥匙串并经子进程环境变量注入 sidecar（查看到的是引用名，不是值）。
- **仅引导、不在 UI 内建的类型**：Apple 公证档案（`apple-codesign` 走 `xcrun notarytool store-credentials`，交互式创建）——页面给步骤卡与「打开终端」按钮，只记录档案名；iOS 的 `POLYPACK_IOS_IDENTITY` / `POLYPACK_IOS_TEAM_ID` 作为非机密应用设置注入 sidecar。
- **签名支持矩阵（诚实展示）**：按目标列出签名链状态——已接入 CLI DAG：Android 家族（apk / aab：`android` / `android-tv` / `fire-tv` / `android-automotive` / `wearos` / `grapheneos`）、iOS / tvOS（ipa，codesign）、watchOS（watch，codesign）、HarmonyOS（hap，hap-sign-tool）；未接入的显示归属与替代路径：桌面 dmg / msi「桌面签名链未接入」、Linux 包与 FreeBSD / pkgsrc「走 `release` 仓库 GPG 签名」、OpenBSD ports「打包腿内 `pkg_sign`（`POLYPACK_OPENBSD_SIGNIFY_KEY`）」、Tizen wgt「平台侧签名工具」、web「无内建签名，SRI 清单」、无签名档案目标「无须签名」。Apple **公证 / staple 不在 CLI DAG 内**：界面给引导步骤与命令，不声称自动完成。
- **Vault 连接**：可选配置 `VAULT_ADDR` / `VAULT_CACERT`（非机密，设置项）与 `VAULT_TOKEN`（存系统钥匙串，注入 sidecar 环境变量）；提供「测试连接」与 KV v2 路径提示（`secret/data/<档案名>`，见 §8.4）。配置后 `source = "vault"` 的凭据显示「可用」。
- **新增凭据向导**：表单直接填业务字段，界面本地拼载荷写入系统钥匙串；口令输入框默认掩码、无回显、不进日志。写完自动「测试读取」（与签名同源解析）并显示「可用于签名」。跨端互读测试是 M4 验收门：原生写入 → CLI 读出可用。
- 环境变量 / Vault 来源的只读展示变量名 / 路径，不显示值；「复制给 CI 的环境变量名」。
- **编辑 / 替换**：已有钥匙串凭据可点「更新」重新打开向导（口令默认留空=保持原值，或重新输入；覆盖写入前确认）；删除凭据二次确认并说明影响的目标。

### 5.5 校验与 SBOM

- **目标范围**：与构建页同一套目标选择器（缺省 = 当前配置声明且本机可达的全部目标；可显式多选 `--target`；工作区可按成员 / 全部成员 `--workspace --app`）。对每个入选目标列出将运行的校验器与预期 SKIP 项。
- 一键「校验」：按目标的已接入校验器逐个给出结论与跳过原因，结果卡可「重新校验」（`retry --from verify`）；「可复现比对」开关（`--reproducible`，提示需设置 `SOURCE_DATE_EPOCH`）；高级模式提供「全部跳过仍视为通过（CI 用）」（`--allow-skipped`）并在结果页标注哪些目标是 SKIP。
- 「生成 SBOM」：写 `.polypack/sbom/<target>/`，完成后给「打开目录」与摘要；说明「SPDX 2.3 / CycloneDX 1.5 / provenance，非 SLSA 认证」。

### 5.6 发布

- **商店提审**（微信 / 支付宝 / 抖音）：目标（`--target`，默认 `quickapp`）→ 渠道（缺省取目标声明；微信 / 支付宝 / 抖音）→ 应用 ID、版本与版本描述（`--description`）→ 核验代码包（自动定位，可改）→ 材料（互斥二选一：表单 / `--metadata-dir` + locale，或 `--materials` JSON 文件）+「只校验材料」（`--check-metadata`，不解析产物 / 凭据、不触网）→ 「预演（dry-run）」→ 确认提交 → 回执时间线（状态、提交号、轮询记录）。重跑按钮注明「已受理会续走轮询，不会重复提交」。
- **快应用**：CLI 目前没有提审客户端（`E_PUBLISH_0002`），界面如实提供「预演 / 定位代码包 / 查看回执」与 `--api-base` 端点输入（需显式填写，无默认），提交按钮禁用并写明「快应用联盟商店提审客户端尚未接入，请在网页控制台人工提交」。不伪造提交成功。
- **OEM / 其他渠道**：`oem-channel`（android-automotive）有占位客户端，四步统一返回 `E_PUB_0006`（需车厂凭据体系，不提交）；Google Play / App Store / 应用市场 / 自托管等 `TargetSpec.publish` 渠道 CLI 没有内建提审客户端（`E_PUBLISH_0002`）。界面按目标列出声明渠道：可提审的（微信 / 支付宝 / 抖音）可点提交，占位渠道禁用并写明原因，其余渠道只显示「无 CLI 提审客户端」与平台控制台指引。`metadata` 告警与 `materials_digest` 在结果卡展示。
- **商店材料编辑**：提供 `store/metadata/<platform>/<locale>.toml` 的结构化表单（微信 / 支付宝，`default` 与可选 locale）：字段含 title / short_description / full_description / keywords / screenshots / privacy_url / support_url，按平台规则显示长度计数（CJK 与全角按 2 计）、必填与数量校验，截图用文件选择器只存相对路径；保存前按 `schema = 1` 校验并列出全部违规项；locale 缺失回退 `default` 的告警显式展示。与 `--materials` JSON 文件模式二选一；「只校验材料」可单独执行。
- **仓库发布**（`release`）：仓库目录（缺省 `.polypack/repo`）、目标勾选（`--target`，如 `ubuntu`→deb、`fedora`→rpm、`freebsd`→pkg、`netbsd`→pkgsrc）、凭据引用（支持全局缺省与逐目标覆盖 `TARGET=REF`）、「只发布变更目标」（`--changed`；`--since <git ref>` 当前版本不支持，给出明确解释而非静默忽略）、`--dry-run` 先看将写入的元数据与签名；完成后展示每目标回执（含 `release-skipped` 幂等跳过原因）。
- **回执历史**：提审与仓库发布页都提供「历史回执」列表（跨多次运行，读 `.polypack/publish/` 与发布回执落点），可点开看状态时间线、提交号、原始响应（已脱敏），并提供「打开回执文件 / 打开仓库目录」。
- **OTA 清单**：`update manifest` 生成器字段（渠道、版本、说明、base-url、平台 / 架构、产物与 `.sig`、pub-date、输出路径、签名凭据）与 `update check`（清单结构校验 + 可选 `--signature` / `--trust-root` 验签）入口；生成后显示 `latest.json`、签名与版本副本路径。另提供**版本副本浏览与回滚**：列出 `<channel>/<version>.json` + `.sig`，选中旧版本可「回滚为 latest.json」（同一份字节与签名，按现有回滚流程提示上传；并说明客户端需允许降级或切回滚渠道）。

### 5.7 插件

- 已装列表：id、版本、发布者、摘要校验状态、签名状态、授权（只读目录 / 可写目录 / 允许域名），点开可编辑授权并显示影响说明（「允许出网：api.example.com」）；每条授权变更需确认。安全字段（`sri` / `signature` / `trust_root`）只读展示并给出配置入口（选择签名文件 / 凭据引用），修改同样需确认。
- 「从签名索引安装」：`plugin add <id[@version]>`，表单含索引路径 / 索引签名、吊销快照 / 吊销签名、索引信任根引用、吊销信任根引用（必须独立密钥）、发布者公钥引用与本地状态目录；`plugin search` 搜索框；全部本地离线（不接受远程 URL）。安装只落盘不执行，结果可「打开安装目录」。
- **启用到项目**：从索引安装后可在当前项目点「启用」——按 `[[plugins]]` 契约写入 `id` / `path` / `sri`（可选 `signature`、`trust_root`），再进入授权编辑；写入前展示将修改的配置行并要求确认。
- **停用 / 移除**：从当前项目移除该插件条目（删除 `[[plugins]]` 对应块，确认影响；不删除索引安装目录，可重新启用）。
- 「新建插件」生成脚手架（`plugin new`：id、目标目录；目录非空时需勾选覆盖 = `--force`）、「检查插件工程」（`plugin check <dir>`：脚手架文件、WIT 同步、产物摘要）、「计算摘要」拖入 `.wasm` 显示 `blake3-…`（`plugin digest`）。
- 沙箱权限用中文解释：「默认无文件、无网络，只有下面列出的才允许」。

### 5.8 工具箱

- **环境体检**：探测矩阵 + 目标可达性；每行「复制安装命令 / 打开官网 / 重新检测」。
- **密钥扫描**：可选扫描目录（缺省工程根）、工作区 / 全历史；命中列表（规则、路径、行号、已脱敏上下文、修复提示）；显示 pre-commit 钩子状态（未安装 / 已安装 / 存在外部钩子），「安装提交钩子」按钮 + 说明 fail-open 行为与卸载方式（删除 `.git/hooks/pre-commit`）。
- **开发预览**：选端口与监听地址（缺省 `127.0.0.1`）→ 启动（内建 dev server）→ 打开浏览器 / 停止；显示当前 build 号与重建状态。
- **设备预览（仅计划）**：设备表达式输入（可多条）、租约时长、计划起点（`--at`）→ 生成租约计划 JSON 预览；明确标注「dry-run，不租真实设备」。
- **清理**：缓存 / 产物 / 打包产物 / 全部 复选 + 默认 dry-run 列表 + 确认执行（`clean --cache|--artifacts|--all --yes`）；上方「存储总览」按类别显示 `.polypack/` 体积（cache / artifacts / packages / sbom / publish / repo / plugin-index）并可打开目录。
- **应用日志**：查看 GUI 与 sidecar 的最近日志（按时间滚动、可复制/导出脱敏诊断包），便于报障；「打开日志目录」。

### 5.9 历史（现有视图升级）

保留现有矩阵 / 详情 / 空状态；新增：原生目录选择与最近项目（替代手输路径）、目标筛选、每目标条数、手动刷新 + 自动刷新开关、本地时区显示（保留 UTC 提示）、产物行「显示文件」、打开历史文件 / 目录。工作区根打开时按成员聚合或切换查看各成员历史（历史记录写入各成员根 `.polypack/history/events.jsonl`）。

### 5.10 设置 / 关于 / 更新

外观（跟随系统 / 浅色 / 深色）、语言（跟随系统 / 中文 / English）、模式（简单 / 高级）、默认 profile、启动行为（恢复上次项目 / 显示首页）、构建完成通知开关（首次开启时请求系统通知权限）、更新渠道（stable / beta）与「检查更新」、诊断导出（脱敏）、关于（GUI 版本、内置 CLI 版本、引擎版本、许可与链接）、重置引导、「打开配置目录」。

更新入口按安装形态呈现：macOS 显示「检查更新（Sparkle）」；Windows 显示「下载并安装新版本」；deb / rpm 显示「由 APT / DNF 软件源升级」与复制命令；AppImage 可选内置更新。文案把「应用更新」与发布页面向用户的「OTA 更新清单」明确区分，避免两个「更新」混淆。

### 5.11 桥接（Bridge）

`polypack bridge` 是跨语言绑定的独立代码生成链路，单独成页（构建分组下）：

- **生成绑定**（`bridge generate`）：语言多选（kotlin / swift / napi，缺省全部）、`--dry-run`（只打印将做什么，不落盘）、`--cache` 开关；产物落 `<root>/bridge/{kotlin,swift,napi}`。
- **Android AAR**（`bridge aar`）：ABI 多选（缺省 arm64-v8a + x86_64）、minSdk（默认值来自 `aar::DEFAULT_MIN_SDK`）、「同时编译 Kotlin classes.jar」开关（缺 kotlinc / JNA 如实告警跳过）、输出路径、profile、`--no-cache`。
- **HarmonyOS NAPI**（`bridge ohos`）：ABI 多选（缺省 arm64-v8a）。
- **wasm 出口**（`bridge wasm`）：输出目录（缺省 `bridge/wasm-bindgen/`）、profile、`--no-cache`。
- 每个子任务先展示所需工具探测状态（NDK / OHOS SDK / kotlinc / wasm-bindgen 等）与修复指引；缺失按 skip-if-missing 如实报告，不产假产物；结果给产物卡片与「在文件夹中显示」。

### 5.12 部署（LINE LIFF）

`polypack deploy line-liff --dir <静态目录> --config <line-liff.toml>`（配置默认 `line-liff.toml`）：

- 提供 `line-liff.toml` 的行内表单编辑（liff_id / endpoint / channel_id / scopes；新建时给示例模板）或原始 TOML 编辑，保存前校验。
- 校验静态目录存在；校验配置 `schema = 1`、`liff_id` / `endpoint` / `channel_id` / `scopes` 必填、`endpoint` 为 HTTPS 且无 fragment、`channel_id` 纯数字、`scopes` 非空。
- 结果页展示解析后的字段与生成的 LINE Developers Console 人工步骤（逐步可复制）。
- 明确标注：dry-run，不联网、不上传、不生成平台包；上传与发布由人在 Console 完成。

### 5.13 目标浏览器

- 全表视图：内建 49 目标（+ 已配置插件目标），可按 tier / 无 UI（`--headless`）/ 宿主 / 是否本机就绪 / 是否有校验器 / 是否有发布渠道筛选；列含 id、tier、格式、builder、hosts、runtime、bridge、verify、publish、experimental、必需探测。
- 目标详情抽屉：一句人话说明 + 探测依赖状态 + 「在此项目构建该目标」快捷按钮 + 复制该目标 JSON（与 `polypack targets --json` 同口径）。
- 纯只读视图，不改工程状态。

### 5.14 农场（worker / submit）

- **worker 标签**（`farm worker`）：农场目录（缺省 `.polypack-farm`）、worker 标识、声明目标（缺省不限）、最多任务数、空闲秒数、缓存后端（`local` / 共享目录 / `s3://…`；S3 端点与凭据走环境变量，界面只显示变量名）、一次性工作目录父路径、凭据下发映射（`档案名=env:变量名`，只填名字不填值）；启动 / 停止；状态卡显示已注册、宿主 / triple、等待任务、完成任务数。
- **submit 标签**（`farm submit`）：农场目录、目标（缺省本宿主可达的全部已声明目标）、profile、等待上限秒、重试次数、构建地工程路径（跨机布局不同时提示显式填写）、缓存后端说明；提交后显示结果与产物清单、失败诊断。
- worker 是长驻服务：启动后在任务坞有独立条目可停止；退出 App 时提示仍在运行的任务；不代管远程调度与共享目录权限。

### 5.15 工作区与打开方式

- 打开方式：原生文件夹选择（默认读取 `<目录>/polypack.toml`）；另有「打开配置文件…」支持任意路径 / 文件名（对应各命令的 `--config`）；最近项目可移除；文件夹或配置文件可拖入窗口 / Dock 图标。
- 工作区根（`[workspace]`）：识别根配置（只有 `schema` + `[workspace].members`）时，项目切换器展示成员与声明顺序；表单可增删成员目录（相对根、拒绝越界与重复 id）；支持对单个成员执行构建 / 校验 / 重试 / 发布（`--app <id>`）或全部成员（`--workspace`）；成员配置分别编辑，工作区根不写应用段。

### 5.16 环境与工具路径（设置页）

GUI 从 Dock / 开始菜单 / 桌面启动时常常拿不到用户 shell 的 PATH 和环境变量（macOS 尤其严重），工具链探测会假报缺失。该页是必需项：

- **PATH 补全**：应用级追加目录列表（如 `~/.cargo/bin`、Android `platform-tools`、`~/Android/Sdk/...`）；macOS 首次启动可一键「从登录 Shell 导入 PATH」（只读一次，之后走应用设置）；Windows / Linux 只继承基线环境变量（PATH / HOME / locale 等最小集合，见契约 §1.3）并显示当前 PATH 来源。
- **工具路径覆盖**（非机密，持久化到 `settings.json`，只注入 sidecar 子进程）：`ANDROID_HOME` / `ANDROID_SDK_ROOT`、`ANDROID_NDK_HOME`、`HARMONYOS_TOOLS`、`EMSDK`、`QNX_SDP_ROOT` / `QNX_HOST` / `QNX_TARGET`、`POLYPACK_APKSIGNER`、`POLYPACK_HAP_SIGN_TOOL`、`POLYPACK_BUNDLETOOL`、`POLYPACK_WGT_LINT`、`POLYPACK_ARES_PACKAGE`、`WR_CC`、`ZEPHYR_BASE`、`ZEPHYR_SDK_INSTALL_DIR`、`POLYPACK_FREERTOS_KERNEL_DIR`、`CIQ_MONKEYC`、`CIQ_DEVKEY` 等；每项显示「继承 / 应用覆盖」、说明与「选择目录 / 文件」「恢复默认」。
- **运行时开关**：`SOURCE_DATE_EPOCH`（可复现构建用，留空 = 不设）、`POLYPACK_IOS_IDENTITY` / `POLYPACK_IOS_TEAM_ID`、`POLYPACK_IOS_EXPORT_METHOD` 等非机密值；改动后「重新检测」即时生效。
- **机密值不落 `settings.json`**：`VAULT_TOKEN`、`POLYPACK_S3_SECRET_ACCESS_KEY` / `AWS_SECRET_ACCESS_KEY` 等由系统钥匙串保存（或沿用进程环境），侧车运行时临时注入子进程环境；界面不回显、日志不记录。
- **诊断显示**：当前生效的 PATH 与覆盖列表可复制进诊断包（脱敏后），供报障与核对。

### 5.17 帮助与退出行为

- 帮助菜单：文档链接（README / INSTALL / GUI / OTA / 插件）、快捷键速查、问题反馈（GitHub Issues）、打开日志目录、诊断导出。
- 退出行为：有运行中构建时退出弹确认；退出时终止所有子进程（dev server、农场 worker、sidecar），不留下孤儿进程；下次启动在任务坞提示上次任务未完成（状态从历史可见）。

### 5.18 首页与项目页规格

- **首页**：顶部问候 + 一个主按钮（无项目时「新建项目」，有项目时「继续构建」）；「最近项目」卡片列表（名称、路径、最近一次构建状态与时间、右击/按钮移除；目录已移走时显示「路径不存在」并可移除或重新定位）；「环境健康」摘要卡（探测就绪 / 缺失数与最高优先级缺失项，点击进入环境页）；「最近构建」列表（最近 5 条，点击进入历史详情）。
- **项目页**：分组表单——包信息（name / version，含命名与路径安全规则提示）、界面（framework、entry、theme_color 带颜色选择器与预览）、核心（crate 路径 + 检测是否存在 Cargo.toml）、目标与格式覆盖（`[targets.*].format`，选项来自该目标打包器支持列表）、发布声明（`[publish].stores`）、体积预算（`[budget].size` / `policy`）、保留策略（`[retention]`）；每字段有说明与「恢复默认」；保存前校验并定位错误字段；未保存修改有离开提示；高级模式可切原始 TOML（语法错误定位到行）。

## 6. 交互与视觉规范（原生控件 + 统一体验）

- **策略**：三端沿用同一套布局、层级、文案与反馈；控件外观用各平台系统控件与材质，不做像素级统一皮肤。品牌通过 Pax 图标、主色点缀与插画出现。
- **色彩**：状态色用系统语义色（macOS system colors / Windows theme resources / libadwaita named colors），深浅色跟随系统；品牌点缀可取站点色：主青 `#0891b2`、辅绿 `#059669`、强调琥珀 `#f59e0b`、危险玫红 `#e11d48`、Pax 锈橙 `#ea580c`。状态不只靠颜色（图标 + 文字）。
- **字体**：平台系统字体（SF Pro / PingFang SC、Segoe UI Variable / Microsoft YaHei、Adwaita Sans / Cantarell / Noto Sans CJK）；路径、摘要、日志用系统等宽字体。
- **尺度**：内容区最大宽度约 1100 px；间距 4/8 栅格；卡片/分组用系统分组样式；动效 150–200 ms，遵守系统「减少动态效果」。
- **原生控件映射**：

| 概念 | macOS | Windows | Linux |
| --- | --- | --- | --- |
| 侧栏 / 导航 | `NavigationSplitView`（源列表样式） | `NavigationView` | `AdwNavigationSplitView` / `AdwViewStack` |
| 主按钮 / 次按钮 | `.borderedProminent` / `.bordered` | `AccentButtonStyle` / 默认按钮 | `.suggested-action` / `.flat` |
| 状态标签 | 胶囊 `Label` + tint | `InfoBadge` / 自定义 Pill | `GtkLabel` + CSS pill |
| 进度 | `ProgressView` | `ProgressRing` / `ProgressBar` | `AdwSpinner` / `GtkProgressBar` |
| 列表 / 表格 | `Table` / `List` | `ListView` / `ItemsRepeater` | `GtkColumnView` / `AdwPreferencesPage` |
| 弹层 / 确认 | `sheet` / `alert` | `ContentDialog` | `AdwDialog` / `AdwAlertDialog` |
| 命令行复制块 | 等宽 `Text` + 复制按钮 | 等宽 `TextBox` + 复制按钮 | `GtkTextView` + 复制按钮 |
| 文件 / 文件夹选择 | `NSOpenPanel` | `FolderPicker` | `GtkFileDialog`（XDG Portal） |
| 通知 | `UNUserNotificationCenter` | `AppNotification` | `Gio.Notification` / libnotify |
| 菜单 | 完整菜单栏 | 标题栏 + `MenuBar` | 主菜单按钮 / `GtkPopoverMenu` |

- **组件职责清单（跨端同名，原生实现）**：主/次/危险按钮、状态标签、目标卡、步骤条、事件流、日志抽屉、诊断卡、空状态、内联提示、确认弹层、进度条、密钥字段、代码块（带复制）、目录选择行、轻提示。
- **状态齐全**：空（给出下一步动作）、加载（系统指示器 / 骨架）、错误（可重试）、无权限（系统设置指引）、离线（只读功能可用）。
- **窗口**：默认 1180×760；最小 960×640；记住窗口位置与尺寸；单实例（再次启动唤起现有窗口）。
- **快捷键**：`⌘/Ctrl+N` 新建、`⌘/Ctrl+O` 打开、`⌘/Ctrl+B` 构建、`⌘/Ctrl+,` 设置、`⌘/Ctrl+K` 命令面板、`Esc` 关闭弹层；macOS 走菜单栏命令，Windows/Linux 同步菜单与加速键。
- **可访问性**：全键盘操作、原生焦点环、语义标签（VoiceOver / 讲述人 / Orca）、对比度 ≥ WCAG AA、状态不只靠颜色、支持 200% 缩放、系统减少动效。
- **i18n**：中/英双语，首启按系统语言；界面文案维护在 `apps/shared/ui-strings.json`，构建时生成三端资源（macOS String Catalog、Windows `.resw`、Linux gettext 或内嵌表）。CLI 诊断的 `message` / `hint` 目前硬编码中文：英文界面下卡片标题、动作按钮与引导用英文，原始诊断文本放「技术详情」折叠区原文展示（见 §8.6）。

## 7. 三端平台设计

| 面 | macOS | Windows | Linux |
| --- | --- | --- | --- |
| 技术栈 | Swift 5.9+ / SwiftUI + AppKit | C# .NET 8 / WinUI 3（Windows App SDK） | Rust / GTK 4 + libadwaita |
| 外观 | 原生标题栏 + 工具栏 + 源列表侧栏、红绿灯 | 原生标题栏 + 贴靠布局；Win11 Mica，Win10 纯色回退；Segoe UI Variable | libadwaita `HeaderBar`；跟随 GTK 深色与字体缩放（X11 + Wayland） |
| 菜单 | 完整菜单栏：文件 / 编辑 / 显示 / 构建 / 窗口 / 帮助；标准「关于」「设置…」 | 应用内 `MenuBar` + 快捷方式；可选 Jump List 最近项目 | 主菜单 `GtkPopoverMenu`；桌面通知 |
| 文件 | `NSOpenPanel`、Finder 中显示、拖文件夹到 Dock / 窗口 | `FolderPicker`、在资源管理器中显示、拖入窗口 | XDG Portal 文件选择器、`xdg-open`、拖入窗口 |
| 凭据 | Keychain（Security framework，服务 `polypack`） | 凭据管理器（CredWrite / Windows.Security.Credentials） | Secret Service（直接复用 `keyring` crate，服务 `polypack`） |
| 通知 | `UNUserNotificationCenter` | `AppNotification`（AppUserModelID） | `Gio.Notification` / libnotify |
| 安装 | `PolyPack.dmg`（拖入 Applications），Universal（arm64 + x86_64）；可选 `brew install --cask` | per-user MSI：`%LocalAppData%\Programs\PolyPack`，无需管理员；开始菜单、可选桌面图标 | `.deb`（apt 自托管仓库）、`.rpm`（dnf 仓库）；AppImage 次要（面向不可变发行版）；不依赖 root 运行 |
| 签名 | Developer ID + Hardened Runtime + 公证 + staple（无证书时构建「未公证」并文档披露） | Authenticode 签 exe 与 MSI（无证书时文档披露 SmartScreen 提示） | 仓库 GPG 签名（复用 `polypack release`） |
| 更新 | Sparkle 2（EdDSA 签名 appcast） | 内置更新器读签名清单（minisign）→ 下载 → 静默安装新 MSI | apt / dnf 仓库升级；AppImage 可选内置更新 |
| 系统集成 | 最近项目、Dock、拖入工程文件夹；非沙箱（需读写用户工程、启动内置 CLI 与工具链）；首次启动从登录 Shell 导入 PATH | 单实例、深色 / 高对比模式、长路径安全（`\\?\` 归一）、无后台常驻；继承基线环境变量（PATH / HOME / locale 等最小集合） | 桌面条目 `Categories=Development;Graphics;`、Pax 图标；无 systemd 常驻服务；环境与 PATH 设置页统一兜底 |
| 快捷键 | `⌘` | `Ctrl` | `Ctrl` |
| 最低版本 | macOS 13+ | Windows 10 1809+（Windows App SDK 支持范围） | GTK 4.10 + libadwaita 1.4 基线（Ubuntu 24.04+ / Fedora 39+ / Debian 13+） |

**Linux 说明**：客户端要启动宿主 `cargo`、Android SDK 等工具并读写任意项目目录；Flatpak 固定运行时沙箱与这一需求冲突（`--filesystem=host` 仍受运行时 glibc / 工具可见性限制），本期不发布 Flatpak，留作未来「仅浏览 / 非构建版」选项。AppImage 因原生 GTK 应用无需打包 WebKit，可用作次要分发。过旧发行版用 AppImage 或源码构建。

**三端保持一致**：信息架构、导航、文案、状态语义、错误卡结构、数据与配置文件格式、CLI 等价命令。
**三端必须原生**：控件、窗口装饰、菜单、文件对话框、系统钥匙串、通知、安装 / 更新 / 卸载方式、路径与快捷键映射。

## 8. 技术架构

### 8.1 分层与代码布局

```text
┌──────────────────┐  ┌──────────────────┐  ┌─────────────────────────┐
│ macOS  SwiftUI   │  │ Windows  WinUI 3 │  │ Linux  GTK4/libadwaita  │
│  Swift + AppKit  │  │  C# .NET 8       │  │  Rust                   │
│  UI + 服务层      │  │  UI + 服务层      │  │  UI + 服务层             │
└────────┬─────────┘  └────────┬─────────┘  └───────────┬─────────────┘
         │  同一 sidecar 契约：参数数组 + --json，stdout JSONL → 事件
         └──────────────────────┼────────────────────────┘
                                ▼
               随包内置 polypack CLI（唯一引擎真源）
```

```text
apps/
  shared/       sidecar 契约（protocol.md）、JSONL 夹具、error-codes.json、ui-strings.json
  macos/        PolyPack（SwiftUI + AppKit，SwiftPM / Xcode 工程）
  windows/      PolyPack.sln（WinUI 3，C# .NET 8）
  linux/        polypack-gui-gtk（Cargo crate，GTK 4 + libadwaita）
```

每个客户端同样三块：**UI 层**（原生）→ **服务层**（项目配置读写与校验、设置、凭据、sidecar 运行器、历史 / 回执读取）→ **sidecar**。三端服务层只做薄封装，不含业务规则。

- 引擎接入：三端都执行随包 CLI，**不依赖用户 PATH 安装**。macOS `Contents/Helpers/polypack`、Windows `<install>\tools\polypack.exe`、Linux `/usr/lib/polypack/polypack`（AppImage 内置）。
- 只读 / 检查类命令（配置摘要、目标表、doctor 的 JSON 报告、历史 JSONL、回执文件）可解析 CLI `--json` 输出或直接读 `.polypack/` 文件；业务真值仍在 Rust crates，三端不复制规则。

### 8.2 Sidecar 契约

- 以参数数组执行（**绝不拼 shell 字符串**），工作目录 = 当前工程根，`env_clear` 后只注入基线 allowlist（再加应用设置与本次任务参数，契约 §1.3）；输出 `--json` 的 JSON Lines，按行解析成事件（UI 节流 ~100 ms 批量刷新）。
- 事件映射到 UI 状态机：`planned` → `probed` → `compiled` / `ui_bundled` → `packaged` → `signed` → `verified` → `budgeted` → 终止（成功 / `failed`）；`warning` 累积；`cached` 显示命中。
- 退出码非零但无 `failed` 事件 → 用 stderr 尾部生成兜底诊断卡；取消 / 超时 → 结束整个进程树（Unix 进程组；Windows Job Object）。
- 每页「高级模式」显示等效命令（如 `polypack build --target linux,web --profile local`）并可复制，便于用户在 CI 复现。
- **任务互斥**：同一时刻全局只运行一个长任务（构建 / 校验 / 桥接 / 发布 / 清理 / 扫描等），其余请求进入任务坞排队并可取消；遵循 `.polypack` 单写者假设，避免历史、回执与产物目录竞争。农场 worker 是独立长驻服务，运行期间在任务坞单独显示并阻止同工程并行构建。
- **子进程生命周期**：dev server、farm worker 是长驻子进程，任务坞提供停止；应用退出 / 崩溃回收时统一终止全部子进程（含等待中的 sidecar），不遗留孤儿进程。
- **环境注入**：所有覆盖项只注入 sidecar 子进程环境（合并顺序：基线 allowlist < 应用设置 < 本次任务参数；不继承桌面会话其余环境变量），绝不改写用户系统环境或 shell 配置。
- **契约夹具**：`apps/shared/fixtures/*.jsonl` 覆盖成功 / 缓存命中 / 警告 / 跳过 / 失败 / 取消六类事件序列，三端各写一组解析与状态机单测，读同一份夹具，防止三端行为漂移。
- **CLI `--json` 缺口审计**：P0 逐子命令核对输出；已知需小增（只增不改，且不改变人读与既有 JSON 字段）：`polypack config validate --json`（读 `polypack.toml` + 目标解析，返回配置诊断与可达性）、`polypack init` 支持 `--name` / `--version`（供新建向导）。其余以现有 `--json` 为准。

### 8.3 工程与会话状态

- 工程文件是唯一真源：三端各用原生 TOML 库做**保注释补丁式编辑**（macOS TOMLKit、Windows Tomlyn、Linux `toml_edit`），保留注释、键序与未知字段；保存前经 `polypack config validate --json` 校验，写临时文件后原子 rename。原始 TOML 模式为整文件校验替换。
- 应用设置：平台配置目录（macOS `~/Library/Application Support/com.polypack.app/settings.json`；Windows `%APPDATA%\PolyPack\settings.json`；Linux `${XDG_CONFIG_HOME:-~/.config}/polypack-app/settings.json`），保存语言、外观、模式、最近项目、首次引导标记、更新渠道、环境与路径覆盖（非机密）；**不存任何凭据**。
- 表单保存语义：显式「保存」按钮 + 未保存修改离开提示；保存前校验，失败不落盘并定位到出错字段；原始 TOML 模式保存即整文件校验替换。
- 读取运行态：`.polypack/history/events.jsonl`、`.polypack/publish/`、`.polypack/sbom/`、`.polypack/packages/`。

### 8.4 凭据写入（原生钥匙串）

- 条目布局必须与 CLI `keyring` crate 一致（服务名 `polypack`，账号 = 档案名），载荷为既有 base64(JSON) 契约：
  - macOS：Security framework `SecItemAdd` / `SecItemCopyMatching`；
  - Windows：凭据管理器（`CredWrite` / `CredRead`，与 keyring crate 的 Windows 后端同目标命名——以互读测试锁定）；
  - Linux：直接使用 `keyring` crate（与 CLI 同 crate，天然一致）。
- 来源矩阵（与 CLI 一致）：build 签名 = keyring；publish = env（App 注入）；release / update / plugin 信任根 = env / keyring / vault；retry --from sign = 可覆盖 env / keyring / vault（仅 Android）。界面不提供 CLI 不支持的来源组合。
- **互读门槛**：M4 验收必须包含「原生 App 写入 → `polypack-sign` 解析成功」的跨进程测试（三端各一条）。
- 载荷构造可小幅扩展 `polypack-sign`（公开构造 / 校验函数 + 单测，不改 CLI 行为），避免三端各自拼 JSON 漂移。
- Apple 公证档案（`xcrun notarytool store-credentials`）与 iOS identity / team ID 走引导与设置注入，见 §5.4。
- 发布凭据（微信 / 支付宝 / 抖音）：App 从钥匙串读出，作为子进程环境变量注入 sidecar（配合 `--credential env:<名>`），不进 argv、不进日志、不留盘。
- 内存口令用零化容器；Debug / 日志保持脱敏；测试断言界面与日志不含凭据值。

### 8.5 安全边界

- 无 WebView、无远程内容；外链用系统浏览器打开（`NSWorkspace` / `ShellExecute` / `xdg-open`）。
- 应用与 sidecar 均需代码签名；macOS 启用 Hardened Runtime（需要的最小 entitlements：允许子进程、钥匙串、文件选择）；Windows 签名 exe 与 MSI；Linux 走 GPG 签名仓库。
- 文件访问只经原生对话框返回路径与最近项目白名单；历史读取仅限工程根下固定相对路径并再次 `redact_path`。
- 插件授权编辑需确认；更新只接受验签（Sparkle EdDSA / Windows 清单 minisign / 仓库 GPG）通过的包；sidecar 来自已签名应用包本身。
- 诊断导出复用脱敏口径（`redact_path` / `Redactor`），不导出凭据与绝对宿主路径。

### 8.6 错误模型

- CLI `Diagnostic { code, message, hint }` → 诊断卡：`apps/shared/error-codes.json` 按错误码前缀维护中英标题与动作（`E_CFG` 配置、`E_PROBE` 工具链、`E_COMPILE` 编译、`E_BND` 打包、`E_SIG` 签名、`E_VERIFY` 校验、`E_PUBLISH` 发布、`E_SCAN` 扫描、`E_PLUGIN` 插件），错误码可复制；原始 `message` / `hint`（当前为中文）放「技术详情」折叠区。
- 常见情况给专属按钮（如 `E_PROBE_0001` → 打开环境体检并高亮缺失项；`E_SIG_0002` → 打开签名页）。

### 8.7 性能与测试

- 目标：三端冷启动 < 1 s（macOS < 0.8 s）；列表 / 历史行虚拟化；事件批量刷新不卡 UI。
- 测试分层：
  - 共享：sidecar JSONL 状态机夹具（三端各一套实现读同一夹具）；错误码映射表全覆盖单测。
  - macOS：XCTest（服务层）+ XCUITest 冒烟；Accessibility Inspector 检查。
  - Windows：xUnit（服务层）+ UI Automation 冒烟（FlaUI / WinAppDriver）；Accessibility Insights 检查。
  - Linux：`cargo test`（服务层）+ widget 冒烟；Accerciser / Orca 检查。
  - 端到端冒烟（三端各一条）：引导 → 打开夹具工程 → 构建 web → 产物存在；安装器冒烟（安装 / 启动 / 卸载 / 残留）进 CI 矩阵。
  - 脱敏断言：日志与诊断导出包不含凭据与宿主绝对路径。

## 9. 安装、分发与更新

- 三端分别构建（GitHub Actions：macos-15 / windows-2022 / ubuntu）：macOS `xcodebuild archive`（Universal）→ 签名 → 公证 → staple → DMG；Windows `dotnet publish`（self-contained x64）→ per-user MSI（WiX）→ Authenticode；Linux `cargo build --release` → deb / rpm（+ 可选 AppImage）→ 复用现有自托管仓库元数据与 GPG 签名。
- 内置 CLI 随包：macOS `Contents/Helpers/polypack`、Windows `<install>\tools\polypack.exe`、Linux `/usr/lib/polypack/polypack`；按宿主 triple 构建并随包签名。
- 更新：macOS Sparkle 2（EdDSA 签名 appcast，托管 GitHub Releases / 官网）；Windows 应用内检查签名清单（minisign，复用现有 release 签名链）→ 下载 → 静默安装新 MSI；Linux apt / dnf 仓库（`polypack release` 生成元数据与签名）；AppImage 可选内置更新。deb / rpm 在设置页显示包管理器升级命令，不做自更新。
- 证书 / 密钥（维护者提供）：Apple Developer ID + 公证凭据、Sparkle EdDSA 私钥、Windows Authenticode 证书、Windows 更新清单 minisign 私钥。缺证书时仍产出构建，About 与文档如实标注「未签名」。
- 官网下载页改为三端大卡片（自动识别当前 OS 并高亮），保留 CLI 安装方式给命令行用户；`docs/INSTALL*.md` 增补「桌面应用安装」章节。
- 数据位置与卸载：工程数据留在用户工程目录；应用设置与缓存可一键清理；卸载不删除用户工程。

## 10. 里程碑与验收

| 里程碑 | 内容 | 验收 |
| --- | --- | --- |
| P0 共享契约 | `apps/shared/`：sidecar JSONL 契约与夹具、错误码中英表、UI 文案源与生成器、CLI `--json` 缺口审计与增补（`config validate`、`init --name/--version`） | 三端都能读同一夹具跑通状态机；文案生成可复现；`polypack scan` 对新文件为绿 |
| P1 三端原生外壳 | SwiftUI / WinUI 3 / GTK4+libadwaita 各自骨架：侧栏、i18n、打开/最近项目（含任意配置文件）、只读配置、doctor、目标浏览器、历史、sidecar 运行器、内置 CLI、环境与工具路径页（PATH 补全 / 覆盖注入 / 重新检测） | 三端原生构建产物可打开夹具工程、跑 doctor、目标浏览器与历史；macOS 从壳层启动也能找到工具链；三端 CI 编译绿 |
| P2 构建主路径 | 三端：目标选择、一键构建、取消、事件流、结果卡、诊断卡、任务坞与任务互斥、通知 | 夹具工程构建 web/linux 成功，产物定位与 CLI 一致；三端契约测试绿 |
| P3 项目编辑 | 新建向导（含冲突覆盖）、配置表单 + 原始 TOML（保注释 / 未知键）、工作区管理与成员构建 | 不手改文件完成新建→构建；保存后 CLI 可读；注释与未知键保留 |
| P4 签名与校验 | 三端凭据向导与系统钥匙串写入、跨端互读测试、签名就绪、校验（含 `--allow-skipped`）、可复现、SBOM、`retry --from sign` | 原生写入 → CLI 可读；界面与日志无凭据值；verify 与 sbom 结果正确 |
| P5 发布、插件与扩展 | publish 向导与回执历史（含 check-metadata、快应用仅预演）、release（`--changed`、逐目标凭据）、OTA、插件索引/授权/check、桥接四页、部署 LINE LIFF、农场 worker/submit、工具箱（扫描/开发预览/设备预览/清理/存储总览/日志）、长驻子进程退出清理 | dry-run 与真实路径口径一致；禁用项给出真实原因；桥接与部署与 CLI 输出一致；退出无孤儿进程 |
| P6 三端安装包与更新 | DMG + 公证 + Sparkle、per-user MSI + 更新器、deb/rpm、下载页改版；删除旧 Tauri `app/` | 三端干净机器安装 / 卸载 / 升级冒烟通过；旧 `app/` 移除 |
| P7 打磨 | 可访问性、快捷键、命令面板、帮助菜单与快捷键速查、测试补齐、文档重写（`docs/GUI*.md`） | 各平台无障碍检查零严重项；三端 e2e 与安装器冒烟入 CI |

## 11. 默认决定与待确认

**设计者决定（可按需推翻）**

1. 三端全部原生 UI：macOS SwiftUI + AppKit（Swift）、Windows WinUI 3（C# .NET 8）、Linux GTK 4 + libadwaita（Rust）；不引入 Electron / Tauri / Flutter / Qt / WebView。
2. 引擎统一经随包 `polypack` CLI sidecar（`--json`）；少量 CLI 增补只增不改。
3. 现有 `app/`（Tauri）弃用，功能迁移并在 P6 删除；`docs/GUI*.md` 重写。
4. 应用名沿用 **PolyPack**；bundle id `com.polypack.app`；图标用 Pax。
5. 默认「简单模式」，高级模式才暴露 CLI 级参数与等效命令。
6. Windows 默认 per-user MSI（无 UAC）+ 内置验签更新；Linux 主推 deb / rpm，AppImage 次要，Flatpak 暂缓；macOS DMG + Sparkle 2。
7. 凭据默认写入系统钥匙串；发布凭据经子进程环境注入 sidecar；Apple 公证档案用 `xcrun notarytool store-credentials` 引导。
8. 三端中英双语，文案单一源生成三端资源；英文界面下 CLI 原始诊断中文原文放技术详情。
9. 不做后台常驻与自动启动；仅构建完成通知。
10. 最低系统基线：macOS 13+、Windows 10 1809+、Linux GTK 4.10 + libadwaita 1.4。

**需要维护者确认 / 提供**

- Apple Developer ID 证书 + 公证凭据、Sparkle EdDSA 私钥与 appcast 托管地址。
- Windows Authenticode 证书、Windows 更新清单签名用的 minisign 私钥与托管地址。
- 是否接受三份原生代码库的维护成本（已用共享契约 / 夹具 / 文案源把差异压到最小）；旧 `app/` 是否立即弃用或保留过渡期。
- 最低系统版本确认；是否上架 Homebrew / winget（Flatpak 本期暂缓）；首发版本号与渠道命名。
