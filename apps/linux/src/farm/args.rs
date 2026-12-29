//! `polypack farm worker / submit` 参数构造与边界校验（与 CLI 标志逐字对齐；不含 `--json`）。
//!
//! 凭据映射只接受 `<档案名>=env:<变量名>`：只填名字，拒绝疑似明文值，错误信息不回显原文。

/// 农场目录缺省值。
pub const DEFAULT_FARM_DIR: &str = ".polypack-farm";
/// submit 的构建地配置缺省值。
pub const DEFAULT_CONFIG: &str = "polypack.toml";
/// worker 空闲超时缺省值（秒）。
pub const DEFAULT_IDLE_SECS: u64 = 60;
/// submit 等待上限缺省值（秒）。
pub const DEFAULT_WAIT_SECS: u64 = 120;
/// submit 重试次数缺省值。
pub const DEFAULT_RETRIES: usize = 1;
/// 构建 profile 取值。
pub const PROFILES: [&str; 2] = ["local", "ci"];

/// 校验通过的凭据下发映射（只含档案名与环境变量名，绝不含值）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialMapping {
    pub profile: String,
    pub env_var: String,
}

impl CredentialMapping {
    /// CLI 参数形态：`<档案名>=env:<变量名>`。
    pub fn arg(&self) -> String {
        format!("{}=env:{}", self.profile, self.env_var)
    }
}

/// `farm worker` 表单输入；空串按 CLI 缺省值归一。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkerInput {
    pub dir: String,
    pub id: String,
    pub targets: Vec<String>,
    pub jobs: String,
    pub idle_secs: String,
    pub cache: String,
    pub work_dir: String,
    /// 每项写作 `档案名=env:变量名`。
    pub credentials: Vec<String>,
}

/// `farm submit` 表单输入；空串按 CLI 缺省值归一。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubmitInput {
    pub config: String,
    pub dir: String,
    pub targets: Vec<String>,
    pub profile: String,
    pub wait_secs: String,
    pub retries: String,
    pub project_dir: String,
    pub cache: String,
}

fn check_local_path(input: &str, label: &str) -> Result<String, String> {
    let value = input.trim();
    if value.is_empty() {
        return Err(format!("请填写{label}"));
    }
    if value.contains("://") {
        return Err(format!("{label}只接受本地路径，不接受 URL：{value}"));
    }
    if let Some(colon) = value.find(':') {
        let prefix = &value[..colon];
        let scheme_like = !prefix.is_empty()
            && !prefix.contains('/')
            && prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        if scheme_like {
            return Err(format!("{label}只接受本地路径，不接受协议前缀 {prefix}:"));
        }
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{label}含控制字符"));
    }
    Ok(value.to_string())
}

fn optional_local_path(input: &str, label: &str) -> Result<Option<String>, String> {
    if input.trim().is_empty() {
        return Ok(None);
    }
    check_local_path(input, label).map(Some)
}

fn parse_u64(raw: &str, default: u64, label: &str) -> Result<u64, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(default);
    }
    value
        .parse::<u64>()
        .map_err(|_| format!("{label}必须为非负整数：{value}"))
}

fn parse_usize(raw: &str, default: usize, label: &str) -> Result<usize, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(default);
    }
    value
        .parse::<usize>()
        .map_err(|_| format!("{label}必须为非负整数：{value}"))
}

fn normalize_profile(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok("local".to_string());
    }
    if PROFILES.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(format!("profile 只能是 local 或 ci：{value}"))
    }
}

fn normalize_worker_id(raw: &str) -> Result<Option<String>, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let bad = value.len() > 128
        || value == "."
        || value == ".."
        || value.starts_with('-')
        || value
            .chars()
            .any(|ch| ch == '/' || ch == '\\' || ch.is_whitespace() || ch.is_control());
    if bad {
        return Err(
            "worker id 非法：需 1–128 个字符，不能含空白、路径分隔符，不能以 - 开头或为 . / .."
                .to_string(),
        );
    }
    Ok(Some(value.to_string()))
}

fn normalize_targets(raw: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for item in raw {
        let value = item.trim();
        if value.is_empty() {
            return Err("目标 id 不能为空".to_string());
        }
        if value.len() > 128
            || value.starts_with('-')
            || value
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control())
        {
            return Err(format!("目标 id 非法：{value}"));
        }
        if !out.iter().any(|existing| existing == value) {
            out.push(value.to_string());
        }
    }
    Ok(out)
}

/// 缓存后端参数校验：`local`、本地共享目录路径或 `s3://<bucket>[/<prefix>]`。
pub fn normalize_cache(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() || value == "local" {
        return Ok("local".to_string());
    }
    if let Some(rest) = value.strip_prefix("s3://") {
        if rest.is_empty() {
            return Err("s3:// 缓存地址缺少桶名（写成 s3://<bucket>[/<prefix>]）".to_string());
        }
        if rest.contains(['?', '#']) {
            return Err("s3:// 缓存地址不接受 query / fragment".to_string());
        }
        let bucket = rest.split('/').next().unwrap_or("");
        if bucket.is_empty() {
            return Err("s3:// 缓存地址缺少桶名（写成 s3://<bucket>[/<prefix>]）".to_string());
        }
        if bucket
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '@')
        {
            return Err("s3:// 桶名含非法字符（空白 / 控制符 / @）".to_string());
        }
        return Ok(value.to_string());
    }
    if value.contains("://") {
        return Err("缓存后端只接受 local、本地共享目录或 s3://<bucket>[/<prefix>]".to_string());
    }
    check_local_path(value, "缓存后端")
        .map_err(|_| "缓存后端只接受 local、本地共享目录或 s3://<bucket>[/<prefix>]".to_string())
}

fn looks_like_secret(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    const PREFIXES: [&str; 16] = [
        "sk-",
        "sk_live_",
        "sk_test_",
        "pk_live_",
        "rk_live_",
        "ghp_",
        "gho_",
        "ghs_",
        "github_pat_",
        "akia",
        "asia",
        "xoxb-",
        "xoxp-",
        "aiza",
        "glpat-",
        "eyj",
    ];
    if PREFIXES.iter().any(|prefix| lower.starts_with(prefix)) {
        return true;
    }
    let has_upper = value.bytes().any(|b| b.is_ascii_uppercase());
    let has_lower = value.bytes().any(|b| b.is_ascii_lowercase());
    let has_digit = value.bytes().any(|b| b.is_ascii_digit());
    value.len() >= 24 && has_upper && has_lower && has_digit
}

/// 校验凭据档案名（只允许名字，不含值）。
pub fn validate_credential_profile(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    let valid = !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if !valid {
        return Err(
            "凭据档案名非法：需 1–64 位 ASCII 字母、数字、-、_、.（不含空白或 =）".to_string(),
        );
    }
    if looks_like_secret(value) {
        return Err("凭据档案名疑似机密值：这里只填档案名，不填值".to_string());
    }
    Ok(value.to_string())
}

/// 校验凭据环境变量名（只允许变量名，不含值）。
pub fn validate_credential_env_var(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    let mut chars = value.chars();
    let first_ok = chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_');
    let rest_ok = chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    if !first_ok || !rest_ok || value.len() > 128 {
        return Err(
            "环境变量名非法：需 1–128 位 ASCII 字母、数字或下划线，且不以数字开头（只填变量名）"
                .to_string(),
        );
    }
    if looks_like_secret(value) {
        return Err("环境变量名疑似机密值：这里只填变量名，不填值".to_string());
    }
    let upper = value.to_ascii_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "PATH" | "HOME" | "IFS" | "ENV" | "BASH_ENV" | "SHELL" | "RUSTC_WRAPPER" | "RUSTFLAGS"
    ) || upper.starts_with("LD_")
        || upper.starts_with("DYLD_")
        || upper.starts_with("CARGO_")
        || upper.starts_with("PYTHON");
    if reserved {
        return Err("该环境变量名属于运行时控制变量，不能作为凭据映射".to_string());
    }
    Ok(value.to_string())
}

/// 解析单行 `档案名=env:变量名`；报错不回显输入原文，避免把误填的明文带进日志。
pub fn parse_credential_mapping(raw: &str) -> Result<CredentialMapping, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("请填写凭据映射：<档案名>=env:<变量名>（只填名字，不填值）".to_string());
    }
    let Some((name, source)) = value.split_once('=') else {
        return Err("凭据映射缺少 =：写成 <档案名>=env:<变量名>（只填名字，不填值）".to_string());
    };
    if source.contains('=') {
        return Err(
            "凭据映射格式非法：只接受 <档案名>=env:<变量名>，不要在界面填写明文值".to_string(),
        );
    }
    let Some(variable) = source.strip_prefix("env:") else {
        return Err("凭据映射只接受 env:<变量名> 来源；明文值绝不填进界面".to_string());
    };
    Ok(CredentialMapping {
        profile: validate_credential_profile(name)?,
        env_var: validate_credential_env_var(variable)?,
    })
}

/// 由档案名 + 环境变量名构造 CLI 参数值。
pub fn credential_arg(profile: &str, env_var: &str) -> Result<String, String> {
    Ok(CredentialMapping {
        profile: validate_credential_profile(profile)?,
        env_var: validate_credential_env_var(env_var)?,
    }
    .arg())
}

/// 构造 `farm worker` 参数：`--dir`、`--id`、重复 `--target`、`--jobs`、`--idle`、`--cache`、
/// `--work-dir`、重复 `--credential`。
pub fn build_worker_args(input: &WorkerInput) -> Result<Vec<String>, String> {
    let dir = if input.dir.trim().is_empty() {
        DEFAULT_FARM_DIR.to_string()
    } else {
        check_local_path(&input.dir, "农场目录")?
    };
    let id = normalize_worker_id(&input.id)?;
    let targets = normalize_targets(&input.targets)?;
    let jobs = parse_usize(&input.jobs, 0, "最多任务数")?;
    let idle = parse_u64(&input.idle_secs, DEFAULT_IDLE_SECS, "空闲秒数")?;
    let cache = normalize_cache(&input.cache)?;
    let work_dir = optional_local_path(&input.work_dir, "工作目录父路径")?;
    let mut credentials = Vec::new();
    for raw in &input.credentials {
        let arg = parse_credential_mapping(raw)?.arg();
        if !credentials.contains(&arg) {
            credentials.push(arg);
        }
    }
    let mut args = vec![
        "farm".to_string(),
        "worker".to_string(),
        "--dir".to_string(),
        dir,
    ];
    if let Some(id) = id {
        args.push("--id".to_string());
        args.push(id);
    }
    for target in targets {
        args.push("--target".to_string());
        args.push(target);
    }
    args.push("--jobs".to_string());
    args.push(jobs.to_string());
    args.push("--idle".to_string());
    args.push(idle.to_string());
    args.push("--cache".to_string());
    args.push(cache);
    if let Some(work_dir) = work_dir {
        args.push("--work-dir".to_string());
        args.push(work_dir);
    }
    for credential in credentials {
        args.push("--credential".to_string());
        args.push(credential);
    }
    Ok(args)
}

/// 构造 `farm submit` 参数：`--config`、`--dir`、重复 `--target`、`--profile`、`--wait`、
/// `--retries`、`--project-dir`、`--cache`。
pub fn build_submit_args(input: &SubmitInput) -> Result<Vec<String>, String> {
    let config = if input.config.trim().is_empty() {
        DEFAULT_CONFIG.to_string()
    } else {
        check_local_path(&input.config, "构建地配置路径")?
    };
    let dir = if input.dir.trim().is_empty() {
        DEFAULT_FARM_DIR.to_string()
    } else {
        check_local_path(&input.dir, "农场目录")?
    };
    let targets = normalize_targets(&input.targets)?;
    let profile = normalize_profile(&input.profile)?;
    let wait = parse_u64(&input.wait_secs, DEFAULT_WAIT_SECS, "等待上限秒数")?;
    let retries = parse_usize(&input.retries, DEFAULT_RETRIES, "重试次数")?;
    let project_dir = optional_local_path(&input.project_dir, "构建地工程路径")?;
    let cache = normalize_cache(&input.cache)?;
    let mut args = vec![
        "farm".to_string(),
        "submit".to_string(),
        "--config".to_string(),
        config,
        "--dir".to_string(),
        dir,
    ];
    for target in targets {
        args.push("--target".to_string());
        args.push(target);
    }
    args.push("--profile".to_string());
    args.push(profile);
    args.push("--wait".to_string());
    args.push(wait.to_string());
    args.push("--retries".to_string());
    args.push(retries.to_string());
    if let Some(project_dir) = project_dir {
        args.push("--project-dir".to_string());
        args.push(project_dir);
    }
    args.push("--cache".to_string());
    args.push(cache);
    Ok(args)
}
