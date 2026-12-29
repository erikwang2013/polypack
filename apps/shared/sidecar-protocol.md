# PolyPack 桌面端 Sidecar 契约

本文件是 macOS（SwiftUI）、Windows（WinUI 3）、Linux（GTK4 / libadwaita）三个原生客户端与 `polypack` CLI 之间的共享契约。JSON 形态以 `crates/` 源码为准（`BuildEvent` 见 `crates/polypack-core/src/events.rs`）。`apps/shared/` 下的机器可读文件是同源契约：

- `fixtures/*.jsonl` — 六份 `BuildEvent` 事件流样本（§7）与两份命令级事件样本（`init.jsonl` §4.4、`config_validate.jsonl` §4.5）
- `error-codes.json` — 全部稳定错误码与修复动作（§3）
- `ui-strings.json` — zh / en 文案唯一来源（§5），由 `tools/gen-ui-strings.mjs` 生成三端资源

## 1. 进程启动与 I/O

### 1.1 参数向量（绝不经过 shell）

每个任务用参数数组直接 `exec`，不拼接 shell 字符串（避免 `|`、空格、引号与 `$()` 注入）。例：

```
polypack build --json --config polypack.toml --target linux --target web --profile local
polypack doctor --json
polypack targets --json [--tier 6] [--headless]
polypack scan --json [--history] [--install-hook] <dir>
polypack init --json [--target app|watchos] [--name <name>] [--version <ver>] [--force] <dir>
polypack config validate --json [--config polypack.toml]      # 见 §4.5
polypack verify --json [--reproducible] [--sbom] [--allow-skipped] [--target <id>]
polypack retry --json --from sign --target android [--credential <profile>]
polypack publish --json --target <id> --channel <ch> --appid <id> --version <ver> [--dry-run] [--check-metadata]
polypack release --json --target <id> --repo <dir> [--dry-run] [--changed]
polypack update manifest --json ... / polypack update check --json ...
polypack plugin new|check|digest --json ...
polypack history --json ...
```

`--json` 是全局标志，可放在子命令前或后。

### 1.2 工作目录

`cwd` = 当前打开的工程根目录（`polypack.toml` 所在目录）。非工程命令（`doctor`、`targets`、`plugin new/check/digest`、`init`、`update`、无工程时的 `scan`）也以工程根为 cwd（没有打开工程时用应用选定的稳定目录），目录参数一律显式传绝对路径，不依赖 cwd 推断。`polypack build --workspace` / `--app <id>` 处理多应用工作区时 cwd 仍是工作区根。

### 1.3 环境变量合并

不整体继承桌面会话环境（GUI 进程的 PATH 往往与登录 Shell 不同，且可能夹带无关机密）。按三层合并，后者覆盖前者：

1. **继承基线**：`PATH`、`HOME`（Windows 为 `USERPROFILE`）、`TMPDIR`/`TEMP`、系统 locale 等最小集合；
2. **应用设置**：`settings.json` 中的 PATH 补全与工具路径覆盖（`POLYPACK_*_ROOT` 一类环境槽），以及系统钥匙串里按需解析出的机密值（仅注入该任务子进程的 env，永不写设置文件、不进 argv、不落日志）；
3. **任务参数**：本次任务临时追加的 env（如 CI 变量），只进该子进程。

`polypack.toml` 里的凭据只以引用名出现；值由 2/3 层注入。绝不把机密值拼进参数向量。

### 1.4 stdout / stderr 与缓冲

- `--json` 时 **stdout 是纯 JSON Lines**：每行一个完整 JSON 对象，UTF-8，行内无换行；无横幅、无进度条、无人类可读输出。
- **stderr 全部捕获**，不解析为事件流；保留尾部（建议环形缓冲最后 64 KiB）作为诊断兜底与「技术详情」展示。`publish` 的告警（`publish 告警：...`）即使 `--json` 也写 stderr。
- 读取端按 `\n` 分行、逐行立刻 `JSON.parse`，处理半行拼接（跨 chunk 缓冲），流结束冲刷残余；不要把整个 stdout 等到进程退出再读（长任务会饿死进度条）。
- CLI 每事件一行 `println!`（Rust stdout 行缓冲），无批量合并；客户端如需限流（设计 §8.2 建议约 100 ms 刷新一次），**只节流 UI 重绘，不节流解析与状态机推进**，否则会丢终态事件。解析端对未知 `event` 值必须忽略而非报错（版本演进安全）。

### 1.5 退出码

| 退出码 | 含义 |
| --- | --- |
| 0 | 成功（允许带 `warning` 事件、允许有跳过目标；`config validate` 合法） |
| 1 | 失败（CLI 把 `Diagnostic` 打到 stderr；`--json` 时另向 stdout 追加全局 `failed` 事件；`config validate` 非法也是 1 但只发 `config_validate` 报告） |
| 其他非零 / 被信号终止 | 失败或取消；无稳定语义，按 stderr 与调用方状态判定 |

CLI 的 `main` 对 `Ok(code)` 用该 code 作退出码，对 `Err(diagnostic)` 打印 `[polypack::E_...] 消息（修复提示：...）` 到 stderr 并退出 1。

`--json` 模式下，`main` 对 `Err(diagnostic)` 还会在 stderr 诊断之前向 stdout 追加一条全局失败事件（流中最后一条）：

```json
{"event":"failed","command":"<命令 id>","code":"polypack::E_...","message":"...","hint":"..."}
```

- `command` 取 CLI 命令 id（`doctor`、`init`、`build`、`history`、`deploy`、`dev`、`clean`、`config`、`bridge`、`farm`、`preview`、`scan`、`retry`、`verify`、`targets`、`plugin`、`publish`、`release`、`update`）；`hint` 仅在诊断带修复提示时出现；退出码仍为 1，stderr 诊断照旧捕获。
- 该事件与流水线 / `publish` 自己发出的 `failed`（带 `stage`，见 §2）同名不同形：`command` 字段是全局事件的判别键。自带阶段失败事件的命令（如 `build` 超预算失败、`publish` 失败）会先发 `failed {stage, code, hint?}`，随后 `main` 再补发一条全局 `failed {command, code, message, hint?}`。
- 自带终态报告的命令：`config validate` 非法返回 `Ok(1)`，只发 `config_validate` 事件，**不发**全局 `failed`；`scan` 命中先发 `scan` 报告、再返回 `Err`，因此 stdout 是 `scan` + 全局 `failed` 两行。

### 1.6 取消 / 超时与进程树

CLI 没有「取消」事件，也不会在收到信号后补发终态事件。客户端发起取消或超时时：

- Unix：子进程放进独立进程组（`setpgid`），先 `SIGTERM` 整组，宽限后 `SIGKILL` 整组（`kill(-pgid, ...)`）；
- Windows：放进 Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），`TerminateJobObject`；
- 整棵进程树都要杀（`cargo`、`npm`/`vite`、`apksigner`、`appimagetool`、打包 hook 等孙进程会持有管道并继续写 stdout）；
- 杀掉后把该任务标为 **cancelled**，即使流已读完且恰好退出 0，也不得覆盖为成功；超时同理（按 cancelled 或 failed 展示，由 UI 策略定，建议超时显示 failed + 超时说明，用户主动取消显示 cancelled）。
- 流被截断（没有终态、退出非零/信号）且**不是**客户端发起的取消 → 视为 failed，用 stderr 尾行按 §3 兜底。
- 应用退出时杀掉全部子进程（含长驻的 `dev` 服务器与 `farm` worker）。

### 1.7 并发模型

全局同时只跑一个长任务（构建 / 校验 / 提审 / 发布 / 清理等），其余进入任务坞排队；`doctor`、`targets` 等只读短查询可并发。`polypack dev` 与 `polypack farm worker` 是长驻子进程，各自占一个槽位、走独立生命周期，不算「长任务」。

## 2. `BuildEvent` 事件表

`BuildEvent` 序列化为 `#[serde(tag = "event", rename_all = "snake_case")]`；字段名即下列名字。`Option` 字段仅在 `Some` 时出现（`skip_serializing_if`），客户端须按缺省处理。

| `event` | 字段（类型） | 发出阶段 / 含义 |
| --- | --- | --- |
| `plugin_granted` | `plugin: string`, `fs_read: string[]`, `fs_write: string[]`, `net: string[]` | 流水线开始前，每个启用插件一条；先于 `planned` |
| `planned` | `targets: string[]`, `excluded: string[]`（形如 `"<id>（<原因>）"`） | `plan`；入选目标与按 `--target all` 排除的目标 |
| `probed` | `found: string[]`, `missing: string[]` | `probe`；默认探测器全集的就绪划分，缺失不阻断 |
| `cached` | `key: string`（64 位十六进制 blake3）, `hit: bool`, `target?: string`, `branch?: "compile"\|"bundle"\|"bridge"` | `compile` / `bundle` / `bridge` 缓存支线各一条；`branch` 标明支线，`target` 为所属目标（`bridge` 无单一目标时省略） |
| `compiled` | `crate_name: string`, `triple: string` | `compile`；缓存命中也会发（从缓存还原产物后同样发） |
| `ui_bundled` | `adapter: string`（当前为 `"react-dom"`） | `bundle`；缓存命中也会发；无 DOM 适配器时该阶段静默跳过、无此事件 |
| `packaged` | `format: string`, `bytes: number`, `target: string`, `path: string` | `package`；每个目标产物一条。fixtures 样本为兼容保留最小字段（`target` / `path` 可缺省），真实 CLI 总是发出 `target`（目标 id）与 `path`（产物路径） |
| `budgeted` | `target: string`, `format: string`, `bytes: number`, `limit: number`, `policy: "warn"\|"fail"`, `code?: string` | `package`；紧跟在对应 `packaged` 之后（见下）；`code` 仅超预算时为 `"polypack::E_BUDGET_0001"`；`[budget].size` 未设时不发 |
| `signed` | `profile: string`（凭据档案名）, `target?: string` | `sign`；仅实际签名成功的目标 |
| `verified` | `checker: string`, `ok: boolean`, `target?: string` | `verify`；已接入校验器逐条（`--sbom` 另有 `sbom-spdx` / `sbom-cyclonedx` / `sbom-provenance`） |
| `published` | `channel: string`, `submission: string` | 提审到终态（通过/上架）。**注意与 release 报告的 `published` 同名不同形**（§4.7） |
| `failed` | `stage: string`, `code: string`, `hint?: string`, `message?: string`, `target?: string` | 流水线节点/Publish 失败，随后 CLI 退出 1（`--json` 时 `main` 还会补发全局 `failed {command, code, message, hint?}`，见 §1.5）；`message` 为诊断原文，`target` 为失败所属目标（无单一目标时省略） |
| `warning` | `stage: string`, `message: string` | 非阻断告警与跳过说明；`message` 是中文原文 |
| `skipped` | `stage: string`, `target: string`, `reason: string` | 目标在 `package` / `sign` / `verify` 被跳过；与原有 `warning` 说明并存（先 `warning` 后 `skipped`），不是失败 |

注意：`--json` 失败时 `main` 追加的全局失败事件同样以 `"event":"failed"` 序列化，但形状是 `{command, code, message, hint?}`（无 `stage`，见 §1.5）——按是否含 `command` 判别；它不属于 `BuildEvent`，不会出现在 fixtures 中。

### 2.1 真实顺序（与设计稿图示的差异）

`plan` → `probe` → (`compile` ∥ `bundle`，事件按节点声明序 `compile` 再 `bundle` 成组冲刷) → `package` → `sign` → `verify`。`publish` 节点当前是占位（不发事件）。

- `budgeted` 在 **`package` 阶段内、紧跟对应 `packaged`** 发出，早于 `signed` / `verified`；设计稿时序图把它画在 `verified` 之后，以本契约为准。`policy: "fail"` 且超预算时，紧跟 `budgeted` 后发 `failed {stage:"package", code:"polypack::E_BUDGET_0001"}`，后续阶段不执行。
- 每个节点的缓存/告警事件在该节点完成时才按层冲刷；`compile` 失败时该节点已缓冲的事件（如 `cached`）先发出，再发 `failed`。
- `sign` 在目标声明了签名档案但本机缺工具/凭据不可用时发 `warning`（`stage:"sign"`）与结构化 `skipped {stage:"sign", target, reason}`，不阻断；未声明签名档案的目标静默跳过。成功签名后还可能追加一条说明性 `warning`（含签名证据与落点）。
- `verify` 的很多正常路径也会发说明性 `warning`（结构检查摘要、未接入校验器的点名、跳过原因），不是失败。客户端应把任何 `warning` 事件计入「有告警」，但不要据此把目标判为跳过；目标级跳过另有 `skipped` 事件（§2.3）。
- `package` / `sign` / `verify` 的目标级跳过会先发原有 `warning`，紧跟一条 `skipped`；**CLI 没有 `cancelled` 事件**。

### 2.2 终态判定（无显式 success / cancelled 事件）

客户端按以下规则把事件流收敛为最终状态：

1. 见到流水线 `failed`（含 `stage`）→ 该任务 **failed**；从事件取 `code` / `hint` / `stage`，`error-codes.json` 查前缀标题与动作。全局 `failed`（含 `command`，见 §1.5）同样可用于取 `code` / `hint` / `message`，但没有 `stage`。
2. 退出码 0 且未见 `failed` → 任务 **done**；若出现过 `warning` 事件则整体结果按「带告警的成功」展示（设计 §5.3 的「警告」结果卡），否则「成功」。
3. 退出码非 0 且未见 `failed`（如 `config validate` 非法只发 `config_validate`、clap 解析失败等）→ **failed**；若流中有全局 `failed {command,...}` 取它的 `code` / `message` / `hint`，否则解析 stderr 尾行按 §3 合成诊断，无错误码时 `code` 为空、直接显示 stderr 尾部。
4. 客户端自己发起了取消/超时 → **cancelled**（无论退出码与已收到的事件，流通常无终态）。
5. 流提前结束（无终态）、非零或信号退出、且非客户端取消 → **failed**，走 §3 兜底。

### 2.3 跳过（skip）的诚实建模

目标级跳过有两种等价信号，旧事件流仅有前者，新事件流两者并存（先 `warning` 后 `skipped`）：

- **结构化事件**（首选）：`skipped {stage, target, reason}`，`stage` ∈ `package` / `sign` / `verify`；`target` 为目标 id，`reason` 为跳过原因。客户端直接把该目标标为 **skipped**，`reason` 进目标卡片。
- **兼容后备**：该目标在 `planned.targets` 里，但没有对应的 `packaged`（或 `signed` / `verified`），同时事件流里有一条 `warning`，其 `stage` 为 `package` / `sign` / `verify` 且 `message` 以 `目标 <id> 未打包：` / `目标 <id> 未签名：` / `目标 <id> 未校验：` 开头（校验器未接入时措辞为 `目标 <id> 的这些校验器未接入：`）。旧客户端据此把该目标标为 **skipped**，并把 warning 文本放进该目标卡片。
- **阶段级跳过**：某阶段整体没跑（如无 `react-dom` 适配器时无 `ui_bundled`、无签名档案时无任何 sign 事件）时没有任何事件，也不产生 warning；不要把它报成失败。`package` 阶段全跳过且无产物时仍可能有 `failed`（例如后续阶段对缺产物的硬错误），按事件为准。
- `warning` 事件本身永远不等于 skipped；`verify` 阶段「所有目标都没有已接入校验器可跑」时 `VerifyStage` 返回 `Skipped` 且只在 verify 自身命令里通过 `E_VERIFY_0002`（无 `--allow-skipped`）报错——`polypack build` 里该情况体现为 verify 的 `warning` + `skipped`。

### 2.4 取消（cancelled）的建模

取消由客户端杀进程树实现（§1.6）。流在任意位置截断，没有任何终态事件；fixture `cancelled.jsonl` 是「`planned` → `probed` → `cached(hit:false)` 后被杀」的形态。客户端不得把截断流当成功。

### 2.5 每目标 UI 阶段状态机

每个入选目标独立推进（同一事件可推进多个目标；带目标字段的事件只作用于该目标）：

```
planned → probed → compiled / ui_bundled → packaged → signed → verified / budgeted → done
```

| 事件 | UI 推进 |
| --- | --- |
| `planned` | 为每个 `targets[i]` 建卡，状态 `planned`；`excluded` 项显示在「已排除目标」列表（不进主流程） |
| `probed` | 阶段 `probed`；toolchain 提示按 `found`/`missing` 展示（不按目标拆分） |
| `cached`（`branch:"compile"`） | 记录对应 `target`（缺省为活动目标）的缓存命中提示，不单独改阶段（`hit:true` 显示「缓存命中」芯片） |
| `compiled` | 推进到 `compiled`（若已到 `ui_bundled` 则保持不回退） |
| `cached`（`branch:"bundle"`） | 同上，命中提示 |
| `ui_bundled` | 推进到 `ui_bundled`（与 `compiled` 并行支线，取就绪较晚者） |
| `packaged` | 推进到 `packaged`；记 `format`、`bytes`（带 `target` 时只作用于该目标） |
| `budgeted` | 对 `target` 记预算判定：无 `code` 正常；有 `code` 且 `policy:"warn"` 标黄并展示超限；`policy:"fail"` 随后 `failed` |
| `signed` | 推进到 `signed`（`profile` 进证据；带 `target` 时只作用于该目标） |
| `verified` | 记一条校验器结果（`checker`+`ok`；带 `target` 时只作用于该目标）；所有 `ok` 完成且无后续失败后推进到 `verified`；`ok:false` 作为告警/失败证据展示 |
| `warning` | 追加到阶段告警列表；旧事件流按 §2.3 若 `message` 点名 `目标 <id> 未打包/未签名/未校验` 则把该目标标 skipped，并结束其推进 |
| `skipped` | 把 `target` 标 skipped 并记 `reason`（§2.3）；不追加到告警列表（同前的 `warning` 已计入） |
| `failed` | 任务与当前阶段节点标 failed；未完成的目标标 failed（带 `stage`/`code`/`hint`/`message`；带 `target` 时只作用于该目标）。带 `command` 的全局 `failed` 只汇总任务级诊断，不推进目标阶段 |
| `plugin_granted` | 顶部/侧栏授权清单展示，不推进目标 |
| `published` | 发布阶段完成（用于提审流程，不改 build 目标阶段） |
| 无 `failed` 且退出码 0 | 所有已跳过之外的目标推进到 `done`；整体成功/警告按 §2.2 |

`budgeted` 与 `verified` 互不依赖：同一目标可能先收到 `budgeted` 再收到 `verified`；以「收到过的最大阶段 + 全部校验器结果」综合显示，不要因事件次序把状态回退。

## 3. 错误模型与 `error-codes.json`

- 每个稳定错误码形如 `polypack::E_<模块>_<四位数字>`；`apps/shared/error-codes.json` 覆盖 `crates/**/*.rs` 中出现的全部码（当前 85 个码、26 个前缀，含 `polypack-core` 之外的 `E_BND` / `E_PUB` / `E_SIG`）。
- 文件结构：

```json
{
  "schema": 1,
  "action_vocabulary": ["fix_project", "open_env", "open_signing", "open_publish", "open_plugins", "open_verify", "open_targets", "retry", "open_docs", "copy_diagnostic"],
  "prefixes": { "E_CFG": { "zh": "项目配置", "en": "Project configuration", "action": "fix_project" } },
  "codes": { "polypack::E_CFG_0002": { "zh": "配置文件解析失败", "en": "Failed to parse the config file", "action": "fix_project" } }
}
```

- 客户端展示顺序：精确查 `codes[code]` → 查前缀 `prefixes[E_<模块>]` → 通用兜底（只显示原始消息与 stderr）。`action` 必须在 `action_vocabulary` 内：`fix_project` 打开工程配置、`open_env` 打开环境/体检页、`open_signing` 打开签名与凭据页、`open_publish` 打开提审/发布页、`open_plugins` 打开插件页、`open_verify` 打开校验与 SBOM 页、`open_targets` 打开目标浏览器、`retry` 重跑当前任务、`open_docs` 打开文档、`copy_diagnostic` 复制诊断。
- 原始 `message` / `hint` 是 CLI 产出的中文文本，按设计 §6 仅放进折叠的「技术详情」，不作为主文案；主标题/动作按 `error-codes.json` 的 zh 或 en 显示。
- stderr 兜底解析（§2.2 规则 3/5）：诊断行格式为 `[polypack::E_XXX_0000] 消息`，有提示时尾部带 `（修复提示：...）`。取 stderr 尾部最后一条匹配 `^\[(polypack::E_[A-Z]+_\d{4})\] (.*)$` 的行作为 `code` + 原始消息；解析不出错误码时把 stderr 尾部原文放进技术详情。

## 4. 命令级 `--json` 事件形态

所有命令的 stdout 都是 JSON Lines；下面每个命令给出真实形状的示例（示例值为合成值）。`project::report` 在 `--json` 时每条单行输出。

### 4.1 `doctor`（退出码恒 0）

首行报告 `event:"doctor"`，随后每个探测器一行 `ProbeResult`（`found` 为 `null` 或 `{id,path,version}`；`note` 为 `null` 或说明）。探测器 id：`rust`、`android-sdk`、`android-ndk`、`harmonyos-sdk`、`xcode`、`msvc`、`emsdk`、`qnx-sdp`。

- 支持可选 `--config <path>`（缺省 `polypack.toml`，相对 cwd）；GUI 打开任意文件名配置时显式传入。
- 报告含 `host: {triple, os, arch}`（当前宿主）；`targets[]` 每项含 `source: "builtin"|"plugin"`。指定配置存在时目标清单并入插件目标；文件缺失、工程加载或注册表异常时非阻断回退到内置清单。
- 探测器行带 `event:"probe"` 与 `host:"<triple>"`；旧客户端可按未带 `event` 的 `id` 行兼容解析。

```json
{"event":"doctor","summary":{"probes":8,"found":2,"missing":6,"targets_ready":3},"host":{"triple":"x86_64-unknown-linux-gnu","os":"linux","arch":"x86_64"},"targets":[{"id":"linux","ready":true,"missing":[],"source":"builtin"},{"id":"android","ready":false,"missing":["android-sdk"],"source":"builtin"}]}
{"event":"probe","host":"x86_64-unknown-linux-gnu","id":"rust","found":{"id":"rust","path":"/home/u/.cargo/bin/cargo","version":"1.88.0"},"required_for":["linux","macos","windows","web"],"note":null}
{"event":"probe","host":"x86_64-unknown-linux-gnu","id":"android-sdk","found":null,"required_for":["android"],"note":"未找到：设置 ANDROID_HOME 或 ANDROID_SDK_ROOT"}
```

### 4.2 `targets`（退出码恒 0）

首行摘要（`tier` 可为 `null`），随后每个目标一行 `event:"target"`。枚举均为 serde 形态：`hosts` ∈ `win|linux|macos|bsd`；`runtime` ∈ `native|wasm|staticlib|html5|none`；`bridge` ∈ `uniffi|napi|wasm-bindgen|cffi|tauri-ipc|html5|none`。

```json
{"event":"targets","tier":null,"headless":false,"count":44}
{"event":"target","id":"linux","tier":1,"hosts":["linux"],"runtime":"native","bridge":"tauri-ipc","ui":["react-dom"],"format":"appimage","builder":"appimage","verify":["appimage-structure","appstream-validate"],"publish":[],"experimental":false,"required_probes":["rust"]}
```

### 4.3 `scan`

成功且无命中：单行 `event:"scan"`；命中（`hits` 非空）时仍先输出该行，随后 CLI 返回 `E_SCAN_0001` 退出 1（stdout 追加全局 `failed {command:"scan",...}`，见 §1.5；stderr 有诊断）。`--install-hook` 输出 `scan-hook` 并退出 0。报告含 `hook: {installed, managed, path}`：`installed` 表示 `.git/hooks/pre-commit` 是否存在，`managed` 表示其中是否含本工具标记（`HOOK_MARKER`）；缺 `.git` 时 `installed:false`、`managed:false`，`path` 仍为 `.git/hooks/pre-commit`。规则 id 例：`pem-private-key`、`github-token`、`aws-access-key`、`google-api-key`、`slack-token`、`appsecret-hex32`、`high-entropy-secret`、`jks-keystore`、`wasm-host-path`、`wasm-env-trace`、`wasm-debug-symbols`。

```json
{"event":"scan","dir":"/work/demo","history":false,"scanned":312,"hits":[{"rule":"pem-private-key","path":"keys/dev.pem","line":1,"excerpt":"⟨已隐去 27 字节⟩","hint":"移出仓库并轮换密钥"}],"skipped":[],"hook":{"installed":true,"managed":true,"path":"/work/demo/.git/hooks/pre-commit"}}
{"event":"scan-hook","installed":"/work/demo/.git/hooks/pre-commit"}
```

### 4.4 `init`（退出码 0；文件已存在且无 `--force` → `E_INIT_0001`，退出 1，stderr 诊断 + 全局 `failed`（§1.5））

`target` 为 `"app"` 或 `"watchos"`；`package` 为 `{name, version}`（模板默认值或被 `--name` / `--version` 覆盖后的实际值）；`files` 是相对路径列表。`--name` / `--version` 复用打包域身份规则校验，非法时不落盘任何文件并以 `E_INIT_0001` 退出 1。

```json
{"event":"init","target":"app","root":"/work/demo","package":{"name":"polypack-app","version":"0.1.0"},"files":[".gitignore","README.md","polypack.toml","core/Cargo.toml","core/src/main.rs","ui/index.html","ui/main.jsx","ui/package.json","ui/tokens.css","ui/vite.config.js","ui/public/icon.svg","ui/public/sw.js"]}
```

### 4.5 `config validate`（已实现）

- 调用：`polypack config validate --json [--config path]`，cwd = 工程根。
- 输出：单行 `config_validate` 事件。
- 退出码：**0 = 合法，1 = 不合法**（`valid:false` 时 stderr 另有诊断；返回 `Ok(1)`，只输出该单行 `config_validate` 报告，**不发**全局 `failed` 事件）。
- 单应用配置校验：TOML 解析与 schema 版本；字段语义（`[package].name` / `version` 按 `ProductInfo::validate`，`[ui].framework` ∈ `react|swiftui|vanilla`，`[ui].entry` 与 `[core].crate` 非空）；`[targets.*].format` 必须是字符串且非空，且被该目标的 provider 支持（`E_TGT_0003`，对不可达与未知目标同样校验格式类型）；未知目标（`E_TGT_0001`）、目标可达性；插件 `signature` / `trust_root` 成对配置（`E_PLUGIN_0008`，即使存在未知目标也校验）；其余规则同 `PolypackConfig::to_job`。
- 工作区根配置：顶层有 `[workspace]` 表且没有 `[package]` 表时按工作区根校验（`polypack_core::workspace::discover`）。合法时 `package` 为空字符串、`targets: []`、`errors: []`，并带 `workspace: {members: [{id, path}]}`（`id` 取成员目录名，`path` 为成员目录绝对路径）；成员目录 / 成员 `polypack.toml` 缺失报 `E_WS_0002`，成员配置非法透传 `E_CFG_*`，`workspace.members` 为 `[]`、`valid:false`、退出 1。
- schema：

```json
{"event":"config_validate","valid":false,"config":"/work/demo/polypack.toml","package":{"name":"polypack-app","version":"0.1.0"},"targets":[{"id":"linux","reachable":true},{"id":"android","reachable":false,"reason":"宿主不可达：目标声明宿主 [Macos]"}],"errors":[{"code":"polypack::E_CFG_0002","message":"polypack.toml 解析失败: ...","hint":"修正 TOML 语法"}]}
{"event":"config_validate","valid":true,"config":"/work/ws/polypack.toml","package":{"name":"","version":""},"targets":[],"errors":[],"workspace":{"members":[{"id":"a","path":"/work/ws/apps/a"}]}}
```

字段：`valid: bool`；`config: string`（绝对路径）；`package: {name, version}`（解析失败或工作区根时为空字符串）；`targets: [{id, reachable: bool, reason?: string}]`；`errors: [{code: string, message: string, hint?: string}]`，`code` 取 `error-codes.json` 已登记的码；`workspace?: {members: [{id, path}]}`（仅工作区根配置出现，单应用配置省略）。合法时 `errors: []`、`valid:true`、退出 0。样本见 `fixtures/config_validate.jsonl`。

### 4.6 `retry`

`--from sign`：先 `retry-plan`，再复用 `BuildEvent` 的 `signed`（带 `target`），再 `retry-signed`（退出 0）。`--from verify` 复用 verify 的 `verified`/`warning`/`skipped` 事件流；`--from publish` 复用 publish 事件流。缺 APK/不支持的目标 → `E_RETRY_0001` 退出 1；非法 `--credential` → `E_PLAN_0002` 退出 1（这些早错无阶段 `failed` 事件，由 §1.5 全局 `failed {command:"retry"}` 带出；`--from verify|publish` 内部失败时沿用各自事件）。`retry-signed` 的 `evidence` 是字符串证据，`digest` 是对签名产物计算的 `sha256:<hex>`（无法读取产物时为空字符串）。

```json
{"event":"retry-plan","from":"sign","target":"android","rerun":true,"tool":"apksigner","input":"/work/demo/.polypack/packages/android/app-unsigned.apk","output":"/work/demo/.polypack/packages/android/app-signed.apk","key_alias":"release","credential":"android-release"}
{"event":"signed","profile":"android-release","target":"android"}
{"event":"retry-signed","from":"sign","target":"android","rerun":true,"credential":"android-release","artifact":"/work/demo/.polypack/packages/android/app-signed.apk","bytes":8123456,"digest":"sha256:5d41402abc4b2a76b9719d911017c592","evidence":"apksigner verify --print-certs: Verified using v2 scheme"}
```

### 4.7 `publish`

- 预演：`--dry-run` 单行 `publish-dry-run`，退出 0，不触网、不落回执。`materials_locale` 可为 `null`，`materials_digest` 可为 `null`，`metadata_warnings` 为字符串数组。
- 真跑：失败时先发 `{"event":"failed","stage":"package|receipt|upload|ready|submit|poll","code":"polypack::E_PUB_*|E_PUBLISH_*","hint"?:...,"message":...,"target"?:...}`（`message` 为发布失败诊断原文；无单一目标时省略 `target`），再把诊断写 stderr 并退出 1（`--json` 时 `main` 随后追加全局 `failed {command:"publish",...}`，见 §1.5）；到终态（Approved/Released）时发 BuildEvent `{"event":"published","channel":...,"submission":...}`，随后发 `publish` 汇总报告（含 `submission` 与 `warnings` 数组，后者镜像 stderr 的 `publish 告警：...` 文本），退出 0。`resumed_from` 是状态名或 `"新执行"`。重跑同一命令幂等：已受理只续轮询，不重复提交。
- `--check-metadata`：单行 `publish-metadata-check`；`violations` 非空时退出 1（stderr 诊断 + 全局 `failed`，见 §1.5）。
- 渠道缺口：快应用联盟商店无 CLI 客户端 → `E_PUBLISH_0002` 退出 1；`oem-channel` 等 OEM 渠道需 OEM 凭据引用，否则 `E_PUB_0006`。两者都在「商店提审」页显示对应文案。
- 普通告警以 `publish 告警：...` 写到 **stderr**（不是 `warning` 事件）；`publish` 汇总报告另带 `warnings: string[]` 镜像这些告警。

```json
{"event":"publish-dry-run","channel":"wechat","target":"wechat","appid":"wx0000000000000001","version":"0.1.0","package":"/work/demo/.polypack/packages/wechat/miniapp/dist/app.rpk","package_bytes":1048576,"package_carrier":"rpk","package_digest":"sha256:5d41402abc4b2a76b9719d911017c592","receipt_key":"wechat:wx0000000000000001:0.1.0:5d41402abc4b2a76b9719d911017c592","credential_reference":"wechat-upload","credential_provider":"keychain","credential_fields":["appid","private_key"],"api_base":null,"materials":true,"materials_locale":"zh-CN","materials_digest":"sha256:7b8b965ad4bca0e41ab51de7b31363a1","metadata_warnings":[],"note":"dry-run：只解析输入，未触网、未落回执（R4：自动化止步提审）"}
{"event":"published","channel":"wechat","submission":"wechat-1780000000000"}
{"event":"publish","channel":"wechat","appid":"wx0000000000000001","version":"0.1.0","digest":"sha256:5d41402abc4b2a76b9719d911017c592","materials_digest":"sha256:7b8b965ad4bca0e41ab51de7b31363a1","state":"Approved","runs":1,"resumed_from":"新执行","receipt":"/work/demo/.polypack/publish/receipts/wechat-1780000000000.json","submission":"wechat-1780000000000","warnings":[],"note":"R4：自动化止步提审——审核结果以平台为准，重跑同键命令只续轮询 / no-op"}
{"event":"publish-metadata-check","platform":"wechat","channel":"wechat","metadata_dir":"/work/demo/store/metadata","locales":["zh-CN","en-US"],"ok":true,"violations":[],"note":"--check-metadata 只校验：不解析产物 / 凭据，不触网、不落回执、不发布"}
```

### 4.8 `release`

- `--dry-run`：`release-dry-run`，退出 0。`repo_kind` ∈ `deb|rpm|pkg|tgz`（仓库类型扩展名）。
- 真跑：`published`（发布成功）或 `release-skipped`（`--changed` 且产物集合未变；`reason:"unchanged"`，`key_source` ∈ `cache_key|manifest_digest`，退出 0）。
- **同名注意**：release 的 `published` 带 `"kind":"release"`，字段是 `target/version/repo/repo_kind/...`，与 `BuildEvent::Published`（`channel/submission`，无 `kind`）不是同一形状；按是否含 `channel` 字段判别。
- `--since` 当前不支持：返回 `E_PLAN_0002` 退出 1。`artifacts` 每项 `{name, bytes, digest}`。

```json
{"event":"release-dry-run","target":"linux","version":"0.1.0","repo":"/work/repo","repo_kind":"deb","manifest_digest":"sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","receipt":"/work/demo/.polypack/release/receipts/linux.json","artifact_count":1,"artifacts":[{"name":"polypack-app_0.1.0_amd64.deb","bytes":26214400,"digest":"sha256:6b86b273ff34fce19d6b804eff5a3f5747ada4eaa22f1d49c01e52ddb7875b4b"}],"cache_hit":false,"credential_given":true,"note":"dry-run：只解析产物与幂等锚点，未写仓库、未落回执"}
{"event":"published","kind":"release","target":"linux","version":"0.1.0","repo":"/work/repo","repo_kind":"deb","manifest_digest":"sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","receipt":"/work/demo/.polypack/release/receipts/linux.json","artifact_count":1,"runs":2,"cache_hit":true,"note":"产物集合与仓库未变：仓库与回执 no-op（runs+1）"}
{"event":"release-skipped","target":"linux","version":"0.1.0","repo":"/work/repo","repo_kind":"deb","manifest_digest":"sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","cache_key":"sha256:3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d","receipt":"/work/demo/.polypack/release/receipts/linux.json","artifact_count":1,"runs":1,"key_source":"manifest_digest","reason":"unchanged","note":"未提供新产物（--changed）：仓库零重写，runs 不递增"}
```

### 4.9 `update`

`update manifest` 生成签名清单（失败诊断退出 1 + 全局 `failed`，见 §1.5）；`update check` 校验清单（`signature_verified` 表示是否带并验证了 GPG 签名；未提供 `--signature` 时仍可返回 0 但该字段为 `false`）。`platform` 为 `<os>-<arch>`。`update_manifest` 另带 `versioned_signature`：版本化清单对应 `.sig` 签名的路径。

```json
{"event":"update_manifest","channel":"stable","version":"0.2.0","platform":"linux-x86_64","manifest":"/work/updates/stable/linux-x86_64/0.2.0.json","signature":"/work/updates/stable/linux-x86_64/0.2.0.json.sig","versioned":"/work/updates/stable/linux-x86_64/0.2.0.json","versioned_signature":"/work/updates/stable/linux-x86_64/0.2.0.json.sig"}
{"event":"update_check","manifest":"/work/updates/stable/linux-x86_64/0.2.0.json","version":"0.2.0","signature_verified":true}
```

### 4.10 `plugin`

- `plugin new`：`plugin-new`（`id`、`dir`、`files`），退出 0。
- `plugin check`：`plugin-check`（`dir`、`files_ok`、`wit_synced`、`artifact`，可选 `digest`）；脚手架文件缺失 → `E_INIT_0001` 退出 1；缺 wasm 制品只告警、`artifact:false` 仍退出 0。
- `plugin digest`：`plugin-digest`（`path`、`digest`，形如 `blake3-<hex>`）。
- 索引安装/搜索（`plugin add` / `plugin search`）：`plugin_add`（`id/version/path/entry/sri/publisher/index_sequence`）；`plugin_search`（`query/index_sequence/results[]`，每项 `id/name/summary/version/sri/publisher/publisher_name`）。

```json
{"event":"plugin-new","id":"acme-audit","dir":"/work/plugins/acme-audit","files":["Cargo.toml","contract/src/lib.rs","src/lib.rs","README.md"]}
{"event":"plugin-check","dir":"/work/plugins/acme-audit","files_ok":true,"wit_synced":true,"artifact":true,"digest":"blake3-af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"}
{"event":"plugin-digest","path":"/work/plugins/acme-audit/target/wasm32-unknown-unknown/release/acme_audit.wasm","digest":"blake3-af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"}
{"event":"plugin_add","id":"acme-audit","version":"0.1.0","path":"/home/u/.local/share/polypack/plugins/acme-audit/0.1.0/plugin.wasm","entry":"/home/u/.local/share/polypack/plugins/acme-audit/0.1.0/entry.json","sri":"blake3-af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","publisher":"ed25519:5f2a...","index_sequence":42}
```

### 4.11 `verify`

- 声明校验器通路（默认）：stdout 是 `warning` / `verified` / `skipped` 事件流（形状同 §2）；`verified` 带 `target`（目标 id）；目标级跳过先发原有 `warning` 再发 `skipped {stage:"verify", target, reason}`（未接入校验器、非本机宿主、缺暂存产物）。全部跳过且未加 `--allow-skipped` → `E_VERIFY_0002` 退出 1（stderr 诊断）；`--allow-skipped` 时退出 0。校验器判缺陷 → `E_VERIFY_0003` 退出 1；SBOM 失败同为 `E_VERIFY_0003`；`--sbom` 的说明性告警与 `verified`（`sbom-spdx` / `sbom-cyclonedx` / `sbom-provenance`）走同一流。
- `--reproducible`：逐目标一行 `verify-reproducible`；匹配时 `{target, format, kind:"file"|"directory", digest, files, match:true}`，不一致时 `{target, format, kind:"file"|"directory"|"mismatch", match:false, mismatches:[...]}` 并抛 `E_VERIFY_0001` 退出 1；无法比对（缺 provider/已签名/缺工具）发 `warning` 事件并跳过该目标，全部跳过 → `E_VERIFY_0002`（除非 `--allow-skipped`）。
- 这两条通路都**不**发流水线 stage 形态的 `failed` 事件；退出 1 时由 §1.5 发全局 `failed {command:"verify",...}`。

```json
{"event":"warning","stage":"verify","message":"目标 linux 的 AppImage 文件头检查：ELF，18432000 字节"}
{"event":"verified","checker":"appimage-structure","ok":true,"target":"linux"}
{"event":"verify-reproducible","target":"linux","format":"appimage","kind":"file","digest":"sha384-2P4m6s0m7m2mZ1n2m5c0m8m1m9m3m6m4m0m2m7m5m1m8m2m4m6m0m3m9m7m1m5m2m4m6m8m0m2m4m5","files":["polypack-app_0.1.0_amd64.AppImage"],"match":true}
```

### 4.12 `history`

`polypack history --json` 直接逐行输出 `HistoryRecord`（无 `event` 字段，与 BuildEvent 区分）：

```json
{"schema_version":1,"build_id":"b-1780000000000","ts":1780000000000,"target":"linux","event":"build","status":"success","duration_ms":4210,"artifact":"polypack-app_0.1.0_amd64.AppImage","artifact_digest":"sha256:5d41402abc4b2a76b9719d911017c592"}
```

`status` ∈ `success|warning|failed`；`artifact` / `artifact_digest` / `error_code` 可缺省；路径已脱敏为工程相对路径或 `<redacted>`。`ts` 是 Unix 毫秒（UTC），UI 按本地时区显示。

### 4.13 其余命令的 JSON 事件（存在但非本契约必测）

- `clean` → 保留原键 `{"event":"clean","dry_run":bool,"entries":N,"bytes":N,"cache_entries":N,"artifact_snapshots":N,"package_dirs":N}`，并新增 `kinds: [{kind:"cache"|"artifacts"|"packages", entries:N, bytes:N, storage:"<path>"}]`（三项按 `cache` / `artifacts` / `packages` 固定顺序；越界的项计数与字节为 0，`storage` 为对应存储根路径）。
- `preview` → `--dry-run` 输出 `{"event":"preview-plan","protocol":"preview/v1","farm_protocol":"farm/v1","job_kind":"preview","dry_run":true,"leases":[...]}`（保留原键，新增顶层 `event`）。
- `farm submit` → `--json` 流先输出 `farm-worker` 事件（`{"event":"farm-worker","action":"registered"|"job_done"|"exited","worker_id":...,"host":...,"triple":...,"job_id"?:...}`；`registered`/`exited` 无 `job_id`，`job_done` 有 `job_id`），末尾为 `farm-result`。`host` / `triple` 在未知 worker 时为空字符串。
- `dev` → `dev_started {url, ui, core}` 与 `dev_rebuilt {build, ui, core}`；`deploy line-liff` → `deploy_dry_run {mode:"line-liff", config, dir, liff_id, channel_id, endpoint, scopes, dry_run:true, network:false, target_spec:false, steps:[...]}`；`bridge` → `bridge-plan` / `bridge-generated` / `bridge-aar` / `bridge-wasm` / `bridge-ohos`；`farm` → `farm-result`。这些命令失败时只有 stderr 诊断与 §1.5 的全局 `failed` 事件（无流水线 stage 形态 `failed`），按 §2.2 规则 3 处理。

## 5. UI 文案与生成器

### 5.1 `ui-strings.json`

顶层 `{"schema": 1, "strings": {"<group>.<key>": {"zh": "...", "en": "..."}}}`。键为点分小写标识；每个键必须同时有非空 `zh` 与 `en`；无 TBD 占位。分组覆盖：`nav`（16 页导航）、`common`、`onboarding`、`home`、`build`、`verify`、`signing`、`publish`、`release`、`deploy`、`plugins`、`targets`、`farm`、`toolbox`、`history`、`settings`、`error`、`state`、`terms`、`help`、`notification`。当前 306 个键。占位符用 `{name}` 形式（例：`build.start_button` 的 `{count}`），三端按各自机制替换。首次启动语言跟随系统（zh → 中文，其余 → 英文）；CLI 原始诊断文本始终只进折叠的「技术详情」。

### 5.2 生成器 `tools/gen-ui-strings.mjs`

零依赖 Node ESM；`node tools/gen-ui-strings.mjs <out-dir>` 读取 `apps/shared/ui-strings.json`（也可 `import { generate, loadUiStrings, renderOutputs, escapeXml }` 复用），写出：

| 文件 | 形态 |
| --- | --- |
| `<out-dir>/macos/Localizable.xcstrings` | Xcode String Catalog JSON：`{"sourceLanguage":"en","strings":{key:{"extractionState":"manual","localizations":{"en":{"stringUnit":{"state":"translated","value":...}},"zh":{...}}}},"version":"1.0"}` |
| `<out-dir>/windows/Strings.resw` | XML：`<?xml version="1.0" encoding="UTF-8"?>` + `<root><data name="key"><value>...</value></data>…</root>`，`& < > " '` 全部实体转义 |
| `<out-dir>/linux/strings.json` | `{"zh": {key: value, ...}, "en": {key: value, ...}}` |

约定：键按码点序（`Array.prototype.sort`）稳定排序；2 空格缩进；文件末尾一个换行；同一输入两次生成逐字节一致；任一键缺 zh/en 或为空 → stderr 报错并退出非零（不写半成品）。校验失败消息列出全部问题键。

**设计留白与决定**：
- macOS 的 `localizations` 直接使用 `"zh"` / `"en"` 作为 locale id（合法 BCP-47；与源文件键一致）。若后续要区分 `zh-Hans` 等区域变体，改生成器映射即可，源文件不必改。
- Windows 单文件 `Strings.resw` 只放**英文中性值**（`<root><data>` 不能承载双语）；中文资源按 WinUI 惯例需要 `zh-CN/Strings.resw` 分目录，留待 Windows 打包步骤扩展生成器（P1）。当前 WinUI 端如需中文，按 `ui-strings.json` 自行取 `zh` 或等待生成器扩展。
- Linux 产物是扁平 JSON，由 GTK 端嵌入 / 映射到 gettext 或资源表，不在本生成器里产出 `.po`。

## 6. 测试

`node --test tools/test/*.test.mjs` 覆盖：

- `shared-contract.test.mjs`：六个 `BuildEvent` fixture 逐行合法 JSON、字符串 `event`、按事件表校验字段与类型、各场景必含/禁止事件（`skipped` 仅允许出现在 `skip.jsonl`，`target` / `branch` / `message` 等可选字段按表校验）；`init.jsonl` / `config_validate.jsonl` 命令级事件形状（含 `package` 对象、`targets` / `errors` 数组与工作区字段）；`error-codes.json` 覆盖 `crates/**/*.rs` 中全部 `polypack::E_[A-Z]+_\d{4}`（防漂移）、每个码与前缀都有非空 zh/en、`action` 属于词表、前缀集合与码集合一致；`ui-strings.json` 每个键非空 zh/en、无 TBD/TODO、键数与必需分组（且与本文档声明的键数一致）；本文件与 `sidecar-protocol.md` 存在且引用全部 fixture / 关键事件（含 `skipped`、`probe`、`preview-plan`、`farm-worker`）。
- `gen-ui-strings.test.mjs`：CLI 两次生成到临时目录逐字节一致并产出三文件；xcstrings 的 JSON 结构与样本值；resw 的 XML 结构、样本键与 `& < > " '` 转义；linux 扁平 JSON 与源一致；缺 zh/en 时非零退出且 stderr 指明问题键；2 空格缩进与末尾换行。

## 7. Fixtures 解读（三端客户端统一用它们驱动状态机测试）

六份 `BuildEvent` fixture 在 `apps/shared/fixtures/`，均由 `BuildEvent` 真实形状组成，只是取值是示意性合成值（不是某次真实构建的逐字节回放；真实运行常多出说明性 `warning`）。客户端测试应把「文件末尾 + 假定退出码」喂给 §2 的状态机。

同目录另有 `init.jsonl`（§4.4 的 `init` 事件，含 `package` 身份）与 `config_validate.jsonl`（§4.5 的 `config_validate` 合法 / 工作区错误样本），用于命令级事件形状测试。

| 文件 | 场景 | 内容要点 | 假定退出码 | 期望最终状态 |
| --- | --- | --- | --- | --- |
| `success.jsonl` | 干净成功 | `plugin_granted` → `planned` → `probed` → `cached(hit:false, target:"linux", branch:"compile")` → `compiled` → `cached(hit:false, target:"linux", branch:"bundle")` → `ui_bundled` → `packaged`（含 `target:"linux"` / `path`）→ `budgeted`（预算内、无 `code`）→ `verified`×2（含 `target:"linux"`）；无 `warning`、无 `failed` | 0 | done / 成功；目标 linux 全阶段通过 |
| `cached.jsonl` | 缓存命中 | `planned` → `probed` → `cached(hit:true, target:"linux", branch:"compile")` → `compiled` → `cached(hit:true, target:"linux", branch:"bundle")` → `ui_bundled` → `packaged` → `budgeted` → `verified`×2 | 0 | done / 成功；注意缓存命中仍发 `compiled` 与 `ui_bundled`；UI 显示缓存命中芯片 |
| `warning.jsonl` | 带告警的成功 | `planned`（含 `excluded`）→ `probed` → `compiled` → `warning`(stage compile) → `warning`(bundle) → `ui_bundled` → `packaged` → `budgeted`（超预算，`policy:"warn"`，`code:"polypack::E_BUDGET_0001"`）→ `warning`(package/sign/verify) → `verified`×2；无 `failed`、无 `skipped` | 0 | done / 警告；每个 `warning` 进对应阶段，budgeted 超限标黄 |
| `skip.jsonl` | 部分目标跳过 | `planned`［linux, android］→ … → `warning {stage:"package", message:"目标 android 未打包：缺少外部打包工具 aapt2（Android SDK build-tools）"}` → `skipped {stage:"package", target:"android", reason:"缺少外部打包工具 aapt2（Android SDK build-tools）"}` → linux 的 `packaged`/`budgeted`/`verified`；没有 android 的 `packaged`；无 `failed` | 0 | linux done；android **skipped**（§2.3，不能算成功也不能算失败）；整体「带告警的成功」 |
| `failed.jsonl` | 构建失败 | `planned` → `probed` → `cached(hit:false, target:"linux", branch:"compile")` → `failed {stage:"compile", code:"polypack::E_COMPILE_0001", hint:"...", target:"linux", message:"..."}`（随后被 `main` 追加全局 `failed {command:"build",...}`） | 1 | failed；错误卡显示 `error-codes.json` 中 E_COMPILE_0001 的 zh/en 标题与动作（`retry`），原始 message/hint 进技术详情 |
| `cancelled.jsonl` | 用户取消 | `planned` → `probed` → `cached(hit:false, target:"linux", branch:"compile")` 后流截断；无任何终态事件 | 由客户端杀进程树（信号/非零） | cancelled（仅当客户端发起了取消；若测试把截断流当「非取消的非零退出」则应走 §2.2 规则 5 判 failed 并解析 stderr 兜底） |

补充约定：fixture 里 `excluded` 形如 `"macos（宿主不可达：目标声明宿主 [Macos]）"`，与真实 `plan` 阶段格式一致；`warning.jsonl` 中 `warning` 的 `message` 是中文原文，UI 不翻译它，只作为技术详情/阶段说明展示；fixtures 的 `packaged` 现已含真实形状的 `target` / `path`，`cached` 含 `target` / `branch`，`verified` 含 `target`（均为可选字段，旧事件流缺省时客户端按 §2.5 活动目标兼容）。
