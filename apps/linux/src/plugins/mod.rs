//! 插件服务层：配置编辑、授权校验/解释、CLI 参数与事件、本地索引状态读取。
//!
//! 纯服务层，不依赖 GTK，可在 `cargo test` 中直接测试；真值仍在 CLI / crates。

pub mod args;
pub mod edit;
pub mod events;
pub mod explain;
pub mod grants;
pub mod model;
pub mod state;

pub use args::{
    AddInstallInput, IndexInput, IndexPaths, build_plugin_add_args, build_plugin_check_args,
    build_plugin_digest_args, build_plugin_new_args, build_plugin_search_args, check_index_files,
    resolve_index_paths, validate_index_input,
};
pub use edit::{
    add_plugin, line_diff, normalize_security, plugin_entries, preview_add_snippet, remove_plugin,
    update_grants, update_security, validate_add_input,
};
pub use events::{
    PluginAddReport, PluginCheckReport, PluginDigestReport, PluginEvents, PluginFailure,
    PluginFinished, PluginNewReport, PluginSearchReport, PluginSearchResult, finish_plugin_events,
    parse_plugin_events,
};
pub use explain::{
    add_confirmation, explain_grants, format_credential_preview, grant_changes, grant_confirmation,
    grants_summary, security_confirmation, security_summary, trust_root_snippet,
};
pub use grants::{
    missing_grant_dirs, parse_plugin_spec, valid_config_plugin_id, valid_index_plugin_id,
    valid_new_plugin_id, validate_grants, validate_local_path, validate_net_domain,
    validate_relative_config_path,
};
pub use model::{
    AddPluginInput, DEFAULT_STATE_DIR, Grants, PluginConfigEntry, TrustRootRef, TrustSource,
    default_trust_profile, format_credential_ref, parse_credential_ref, parse_plugins_text,
    read_plugins, validate_env_var, validate_profile_name, validate_trust_root,
};
pub use state::{
    IndexState, InstalledListing, InstalledPlugin, effective_state_dir, read_installed,
    relative_to_root,
};
