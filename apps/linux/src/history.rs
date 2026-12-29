//! 构建历史：JSONL 读取/脱敏、工作区聚合、筛选、时间格式化与产物路径解析。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 工程外路径占位符（与 `polypack-core` 一致）。
pub const REDACTED_PATH: &str = "<redacted>";

/// 与 `crates/polypack-core/src/events.rs` 同形的历史记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRecord {
    pub schema_version: u32,
    pub build_id: String,
    pub ts: u64,
    pub target: String,
    pub event: String,
    pub status: String,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}
/// 历史文件路径：`<root>/.polypack/history/events.jsonl`。
pub fn history_path(root: &Path) -> PathBuf {
    root.join(".polypack").join("history").join("events.jsonl")
}
/// 历史读取结果：有效记录与跳过的坏行数。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryRead {
    pub records: Vec<HistoryRecord>,
    pub skipped: usize,
}
/// 读取历史 JSONL：缺失文件视为空；其他 IO 错误返回可读错误文本；坏行跳过并计数；绝对产物路径再次脱敏。
pub fn load_history_file(root: &Path) -> Result<HistoryRead, String> {
    let path = history_path(root);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(HistoryRead::default());
        }
        Err(err) => return Err(format!("{}: {err}", path.display())),
    };
    let mut out = HistoryRead::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<HistoryRecord>(line) {
            Ok(mut record) => {
                if let Some(artifact) = &record.artifact {
                    record.artifact = Some(redact_artifact(root, artifact));
                }
                out.records.push(record);
            }
            Err(_) => out.skipped += 1,
        }
    }
    Ok(out)
}
/// 读取历史 JSONL（忽略读取错误，供只读摘要调用）。
pub fn read_history(root: &Path) -> HistoryRead {
    load_history_file(root).unwrap_or_default()
}
/// 产物路径脱敏：工程内绝对路径转相对；工程外绝对路径与 `..` 穿越写 `<redacted>`。
pub fn redact_artifact(root: &Path, artifact: &str) -> String {
    let path = Path::new(artifact);
    if path.is_absolute() {
        let root_canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let candidate = match std::fs::canonicalize(path) {
            Ok(canon) => canon,
            Err(_) => {
                // 无法解析时按字典路径判断：含 `..` 可能跳出工程根。
                if path
                    .components()
                    .any(|part| matches!(part, Component::ParentDir))
                {
                    return REDACTED_PATH.to_string();
                }
                path.to_path_buf()
            }
        };
        return match candidate.strip_prefix(&root_canon) {
            Ok(relative) if relative.as_os_str().is_empty() => ".".to_string(),
            Ok(relative)
                if !relative
                    .components()
                    .any(|part| matches!(part, Component::ParentDir)) =>
            {
                relative.to_string_lossy().replace('\\', "/")
            }
            _ => REDACTED_PATH.to_string(),
        };
    }
    let normalized = artifact.replace('\\', "/");
    if normalized.split('/').any(|part| part == "..") {
        REDACTED_PATH.to_string()
    } else {
        normalized
    }
}
/// 将记录中的产物路径解析为工程根内的路径；脱敏占位符、越界/穿越或符号链接逃逸返回 `None`。
/// 不要求文件存在：缺失时仍返回词法安全路径，供界面打开父目录或提示。
pub fn resolve_artifact(root: &Path, artifact: &str) -> Option<PathBuf> {
    let trimmed = artifact.trim();
    if trimmed.is_empty() || trimmed == REDACTED_PATH {
        return None;
    }
    let relative = redact_artifact(root, trimmed);
    if relative.is_empty() || relative == REDACTED_PATH || relative == "." {
        return None;
    }
    let rel = Path::new(&relative);
    let allowed = |part: Component<'_>| matches!(part, Component::Normal(_) | Component::CurDir);
    if rel.is_absolute() || !rel.components().all(allowed) {
        return None;
    }
    let root_canon = std::fs::canonicalize(root).ok()?;
    let joined = root.join(rel);
    if joined.exists() {
        let target = std::fs::canonicalize(&joined).ok()?;
        return target.starts_with(&root_canon).then_some(joined);
    }
    // 文件缺失时检查最近的已存在祖先，阻止通过符号链接目录逃出根。
    let mut ancestor = joined.as_path();
    loop {
        if ancestor.exists() {
            let canon = std::fs::canonicalize(ancestor).ok()?;
            return canon.starts_with(&root_canon).then_some(joined);
        }
        if ancestor == root {
            break;
        }
        ancestor = ancestor.parent()?;
    }
    Some(joined)
}
/// 工作区成员：`id` 为成员目录最后一段（与 CLI 成员 id 口径一致）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceMember {
    pub id: String,
    pub root: PathBuf,
}
/// 带来源标记的历史记录：`member` 为 `None` 表示根目录记录（或非工作区）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRecord {
    pub member: Option<String>,
    pub root: PathBuf,
    pub record: HistoryRecord,
}
/// 聚合后的目标视图：保留最新记录字段、统计与带成员标签的最近记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGroup {
    pub target: String,
    pub latest_status: String,
    pub latest_ts: u64,
    pub latest_duration_ms: u64,
    pub artifact: Option<String>,
    pub artifact_digest: Option<String>,
    pub error_code: Option<String>,
    pub latest_member: Option<String>,
    pub latest_root: PathBuf,
    pub success_count: usize,
    pub warning_count: usize,
    pub failure_count: usize,
    /// 最新在前；`recent` 条数由 `aggregate_scoped` 的 `limit` 决定（0 表示全部）。
    pub recent: Vec<MemberRecord>,
}
/// 单个目标聚合视图（兼容旧调用：不含成员信息）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetHistory {
    pub target: String,
    pub latest_status: String,
    pub latest_ts: u64,
    pub latest_duration_ms: u64,
    pub artifact: Option<String>,
    pub artifact_digest: Option<String>,
    pub error_code: Option<String>,
    pub success_count: usize,
    pub warning_count: usize,
    pub failure_count: usize,
    /// 最新在前，最多 `recent_limit` 条。
    pub recent: Vec<HistoryRecord>,
}
/// 作用域读取结果：记录带成员标签，另含跳过坏行数、成员列表与读取错误。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScopedHistory {
    pub records: Vec<MemberRecord>,
    pub skipped: usize,
    pub workspace: bool,
    pub members: Vec<WorkspaceMember>,
    pub error: Option<String>,
}

/// 识别工作区根：读取根 `polypack.toml`，按声明顺序列出合法成员目录与 id。
pub fn detect_workspace(root: &Path) -> Vec<WorkspaceMember> {
    detect_workspace_checked(root).1
}

/// 工作区成员解析：返回（是否工作区, 合法成员, 非法成员错误），拒绝越界与符号链接逃逸。
fn detect_workspace_checked(root: &Path) -> (bool, Vec<WorkspaceMember>, Vec<String>) {
    let Ok(project) = crate::project::open_folder(root) else {
        return (false, Vec::new(), Vec::new());
    };
    if !project.summary.is_workspace {
        return (false, Vec::new(), Vec::new());
    }
    let mut members = Vec::new();
    let mut errors = Vec::new();
    for raw in &project.summary.workspace_members {
        match crate::workspace::resolve_member(root, raw) {
            Ok(dir) => members.push(WorkspaceMember {
                id: crate::build_plan::workspace_member_id(raw),
                root: dir,
            }),
            Err(err) => errors.push(err),
        }
    }
    (true, members, errors)
}

/// 按根列表读取记录并打成员标签；返回记录、跳过坏行合计与错误文本。
pub fn load_member_records(
    roots: &[(Option<String>, PathBuf)],
) -> (Vec<MemberRecord>, usize, Option<String>) {
    let mut records = Vec::new();
    let mut skipped = 0usize;
    let mut errors = Vec::new();
    for (member, root) in roots {
        match load_history_file(root) {
            Ok(read) => {
                skipped += read.skipped;
                records.extend(read.records.into_iter().map(|record| MemberRecord {
                    member: member.clone(),
                    root: root.clone(),
                    record,
                }));
            }
            Err(err) => errors.push(err),
        }
    }
    let error = (!errors.is_empty()).then(|| errors.join("; "));
    (records, skipped, error)
}

/// 读取历史作用域：非工作区仅根历史；工作区根同时聚合根与各成员历史。
pub fn load_history_scoped(root: &Path) -> ScopedHistory {
    let (is_workspace, members, member_errors) = detect_workspace_checked(root);
    let mut roots = vec![(None, root.to_path_buf())];
    roots.extend(
        members
            .iter()
            .map(|member| (Some(member.id.clone()), member.root.clone())),
    );
    let (records, skipped, read_error) = load_member_records(&roots);
    let mut errors = member_errors;
    if let Some(err) = read_error {
        errors.push(err);
    }
    let error = (!errors.is_empty()).then(|| errors.join("; "));
    ScopedHistory {
        records,
        skipped,
        workspace: is_workspace,
        members,
        error,
    }
}

/// 按目标聚合（支持条数上限 `limit`，0 表示全部）、目标筛选与成员筛选；成员标签保留在记录上。
pub fn aggregate_scoped(
    records: &[MemberRecord],
    limit: usize,
    target_filter: Option<&str>,
    member_filter: Option<&str>,
) -> Vec<TargetGroup> {
    let mut groups: BTreeMap<String, Vec<MemberRecord>> = BTreeMap::new();
    for item in records {
        if let Some(member) = member_filter
            && item.member.as_deref() != Some(member)
        {
            continue;
        }
        if let Some(target) = target_filter
            && item.record.target != target
        {
            continue;
        }
        groups
            .entry(item.record.target.clone())
            .or_default()
            .push(item.clone());
    }
    let mut out: Vec<TargetGroup> = groups
        .into_iter()
        .map(|(target, mut items)| {
            items.sort_by(|a, b| {
                b.record
                    .ts
                    .cmp(&a.record.ts)
                    .then_with(|| b.record.build_id.cmp(&a.record.build_id))
                    .then_with(|| b.record.duration_ms.cmp(&a.record.duration_ms))
            });
            let latest = items[0].clone();
            let count = |status: &str| {
                items
                    .iter()
                    .filter(|item| item.record.status == status)
                    .count()
            };
            let success_count = count("success");
            let warning_count = count("warning");
            let failure_count = count("failed");
            let MemberRecord {
                member: latest_member,
                root: latest_root,
                record: latest_record,
            } = latest;
            let recent = if limit == 0 {
                items
            } else {
                items.into_iter().take(limit).collect()
            };
            TargetGroup {
                target,
                latest_status: latest_record.status,
                latest_ts: latest_record.ts,
                latest_duration_ms: latest_record.duration_ms,
                artifact: latest_record.artifact,
                artifact_digest: latest_record.artifact_digest,
                error_code: latest_record.error_code,
                latest_member,
                latest_root,
                success_count,
                warning_count,
                failure_count,
                recent,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.latest_ts
            .cmp(&a.latest_ts)
            .then_with(|| a.target.cmp(&b.target))
    });
    out
}

/// 按目标聚合（旧接口）：目标按最近构建时间倒序（并列按 id 升序），组内记录按时间倒序。
pub fn aggregate(records: &[HistoryRecord], recent_limit: usize) -> Vec<TargetHistory> {
    let tagged: Vec<MemberRecord> = records
        .iter()
        .cloned()
        .map(|record| MemberRecord {
            member: None,
            root: PathBuf::new(),
            record,
        })
        .collect();
    aggregate_scoped(&tagged, recent_limit, None, None)
        .into_iter()
        .map(|group| TargetHistory {
            target: group.target,
            latest_status: group.latest_status,
            latest_ts: group.latest_ts,
            latest_duration_ms: group.latest_duration_ms,
            artifact: group.artifact,
            artifact_digest: group.artifact_digest,
            error_code: group.error_code,
            success_count: group.success_count,
            warning_count: group.warning_count,
            failure_count: group.failure_count,
            recent: group.recent.into_iter().map(|item| item.record).collect(),
        })
        .collect()
}

/// 当前作用域下出现过的目标（按名称排序，供筛选下拉使用）。
pub fn available_targets(records: &[MemberRecord], member_filter: Option<&str>) -> Vec<String> {
    let mut set = BTreeSet::new();
    for item in records {
        if member_filter.is_some_and(|member| item.member.as_deref() != Some(member)) {
            continue;
        }
        set.insert(item.record.target.clone());
    }
    set.into_iter().collect()
}

/// 历史文件变更签名（长度 + 修改时间），供自动刷新比较；缺失文件记 `-`。
pub fn history_signature(root: &Path) -> String {
    let members = detect_workspace(root);
    let paths = std::iter::once(history_path(root))
        .chain(members.iter().map(|member| history_path(&member.root)));
    let mut out = String::new();
    for path in paths {
        let part = std::fs::metadata(&path)
            .ok()
            .map(|meta| {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_nanos())
                    .unwrap_or(0);
                format!("{}:{modified}", meta.len())
            })
            .unwrap_or_else(|| "-".to_string());
        out.push_str(&part);
        out.push('|');
    }
    out
}

/// 时间戳（毫秒）→ 本地时间 `YYYY-MM-DD HH:MM:SS`。
pub fn format_timestamp(ts_ms: u64) -> String {
    let seconds = (ts_ms / 1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&seconds, &mut tm).is_null() };
    if !ok {
        return ts_ms.to_string();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

/// 将 Unix 毫秒按固定 UTC 偏移（秒）格式化为 `YYYY-MM-DD HH:MM`；纯函数，不读进程时区。
pub fn format_timestamp_offset(ts_ms: u64, offset_secs: i64) -> String {
    let shifted = (ts_ms / 1000) as i64 + offset_secs;
    let seconds = shifted as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::gmtime_r(&seconds, &mut tm).is_null() };
    if !ok {
        return ts_ms.to_string();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

/// UTC 时间 `YYYY-MM-DD HH:MM`。
pub fn format_timestamp_utc(ts_ms: u64) -> String {
    format_timestamp_offset(ts_ms, 0)
}

/// 本地时区相对 UTC 的偏移秒数（无法解析时退化为 0）。
pub fn local_utc_offset_secs(ts_ms: u64) -> i64 {
    let seconds = (ts_ms / 1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&seconds, &mut tm).is_null() };
    if !ok {
        return 0;
    }
    tm.tm_gmtoff as i64
}

/// 本地时间 + UTC 提示：`2026-12-30 01:23 (UTC 2026-12-29 17:23)`；本地即 UTC 时显示 `(UTC)`。
pub fn format_timestamp_local_utc(ts_ms: u64) -> String {
    let local = format_timestamp_offset(ts_ms, local_utc_offset_secs(ts_ms));
    let utc = format_timestamp_utc(ts_ms);
    if local == utc {
        format!("{local} (UTC)")
    } else {
        format!("{local} (UTC {utc})")
    }
}

/// 耗时毫秒 → 可读文本。
pub fn format_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        let total_seconds = ms / 1000;
        format!("{}m {}s", total_seconds / 60, total_seconds % 60)
    }
}

#[cfg(test)]
mod tests;
