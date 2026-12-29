//! 仓库发布与 OTA 更新服务层：参数构造、事件解析、回执历史、版本副本与回滚、Vault 注入。
//!
//! 只在 `apps/linux` 内做界面所需的薄封装；发布 / OTA 真值仍以 CLI `--json` 事件为准。
//! 凭据只传引用，值只经 sidecar `extra_env` 注入，不进 argv、日志与界面。

pub mod args;
pub mod credentials;
pub mod events;
pub mod ota;
pub mod receipts;

pub use args::{
    REPO_FORMATS, ReleaseArgsInput, RepoTargetChoice, UpdateCheckInput, UpdateManifestInput,
    build_release_args, build_update_check_args, build_update_manifest_args, is_repo_format,
    repo_target_choices,
};
pub use credentials::{
    VAULT_TOKEN_ENV, VaultEnvError, is_vault_ref, load_system_vault_env, refs_need_vault,
    vault_env_for_refs, with_vault_env,
};
pub use events::{
    CommandFailure, ReleaseArtifact, ReleaseEvents, ReleaseFinished, ReleaseKind, ReleaseReport,
    UpdateCheckReport, UpdateEvents, UpdateFinished, UpdateManifestReport, finish_release,
    finish_update, parse_release_events, parse_update_events,
};
pub use ota::{
    OtaVersion, OtaVersions, RollbackError, RollbackResult, channel_dir, list_versions,
    rollback_selected, rollback_to_latest, valid_channel_segment, version_sig_path,
};
pub use receipts::{
    RELEASE_RECEIPT_SCHEMA_VERSION, ReleaseReceipt, ReleaseReceiptHistory, ReleaseReceiptRecord,
    load_release_receipt, read_release_receipts, release_receipt_root, repo_kind_display,
};

/// `--since` 被禁用时提示引用的稳定错误码（CLI 同码）。
pub const E_PLAN_0002: &str = "polypack::E_PLAN_0002";
/// release 默认仓库目录（相对工程根）。
pub const DEFAULT_REPO_DIR: &str = ".polypack/repo";
/// OTA 版本浏览默认更新根目录（相对工程根）。
pub const DEFAULT_UPDATES_DIR: &str = ".polypack/updates";
/// OTA 渠道默认值。
pub const DEFAULT_CHANNEL: &str = "stable";

/// OTA 平台键候选（与 CLI `OS` / `ARCH` 一致）。
pub const OTA_OS: [&str; 3] = ["linux", "darwin", "windows"];
pub const OTA_ARCH: [&str; 4] = ["x86_64", "aarch64", "i686", "armv7"];

/// 凭据引用写法说明（界面提示，不含任何值）。
pub fn credential_ref_hint(lang: &str) -> String {
    if lang == "zh" {
        "写 `env:变量名` / `keyring[:条目名]` / `vault[:条目名]`（如 `keyring:linux-repo-gpg`）；按目标覆盖写 `TARGET=引用`。凭据值绝不进入命令行。".to_string()
    } else {
        "Use `env:VAR` / `keyring[:entry]` / `vault[:entry]` (e.g. `keyring:linux-repo-gpg`); per-target overrides use `TARGET=REF`. Credential values never enter the command line.".to_string()
    }
}
