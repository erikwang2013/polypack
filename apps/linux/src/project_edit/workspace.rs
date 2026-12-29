//! 工作区根配置的成员列表编辑与校验（规则与 `polypack_core::workspace` 同口径）。

use std::path::{Component, Path, PathBuf};

use toml_edit::{Array, Item, Value};

use super::doc::{ProjectDoc, section, set_value, table_mut};

/// 工作区成员路径 / 声明错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberError {
    Empty,
    Absolute(String),
    Escape(String),
    Duplicate(String),
    DuplicateId {
        id: String,
        previous: String,
        current: String,
    },
}

impl std::fmt::Display for MemberError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "工作区成员路径不能为空"),
            Self::Absolute(member) => write!(f, "工作区成员路径必须是相对路径: {member}"),
            Self::Escape(member) => write!(f, "工作区成员路径越出工作区根: {member}"),
            Self::Duplicate(member) => write!(f, "工作区成员重复: {member}"),
            Self::DuplicateId {
                id,
                previous,
                current,
            } => write!(f, "工作区成员 id 重复: {id}（{previous} 与 {current}）"),
        }
    }
}

impl std::error::Error for MemberError {}

/// 成员目录状态（用于成员行提示）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberStatus {
    Ready,
    MissingConfig,
    MissingDir,
    InvalidPath,
}

/// 规范化成员路径：只接受工作区根内的相对路径（`.` 忽略、`..` 不得越顶）。
pub fn normalize_member(input: &str) -> Result<String, MemberError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(MemberError::Empty);
    }
    let raw = Path::new(trimmed);
    if raw.is_absolute() {
        return Err(MemberError::Absolute(trimmed.to_string()));
    }
    let mut relative = PathBuf::new();
    for component in raw.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !relative.pop() {
                    return Err(MemberError::Escape(trimmed.to_string()));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(MemberError::Absolute(trimmed.to_string()));
            }
        }
    }
    if relative.as_os_str().is_empty() {
        return Err(MemberError::Empty);
    }
    Ok(relative.to_string_lossy().into_owned())
}

fn member_id(relative: &str) -> Option<&str> {
    Path::new(relative)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
}

/// 校验整份成员列表：规范化、拒绝越界、重复路径与重复 id。
pub fn validate_workspace_members(members: &[String]) -> Result<Vec<String>, MemberError> {
    let mut normalized = Vec::with_capacity(members.len());
    let mut ids: Vec<(String, String)> = Vec::new();
    for member in members {
        let relative = normalize_member(member)?;
        if normalized.contains(&relative) {
            return Err(MemberError::Duplicate(relative));
        }
        let id = member_id(&relative).ok_or(MemberError::Empty)?.to_string();
        if let Some((_, previous)) = ids.iter().find(|(existing, _)| *existing == id) {
            return Err(MemberError::DuplicateId {
                id,
                previous: previous.clone(),
                current: relative,
            });
        }
        ids.push((id, relative.clone()));
        normalized.push(relative);
    }
    Ok(normalized)
}

/// 成员目录状态（检查目录与 `polypack.toml` 是否就绪）。
pub fn member_status(root: &Path, member: &str) -> MemberStatus {
    let Ok(relative) = normalize_member(member) else {
        return MemberStatus::InvalidPath;
    };
    let dir = root.join(relative);
    if !dir.is_dir() {
        return MemberStatus::MissingDir;
    }
    let Ok(resolved) = crate::workspace::resolve_member(root, member) else {
        return MemberStatus::InvalidPath;
    };
    if resolved.join(crate::project::CONFIG_FILE).is_file() {
        MemberStatus::Ready
    } else {
        MemberStatus::MissingConfig
    }
}

impl ProjectDoc {
    /// `[workspace].members` 按声明顺序（缺失 / 非字符串项跳过）。
    pub fn workspace_members(&self) -> Vec<String> {
        section(&self.doc, "workspace")
            .and_then(|table| table.get("members"))
            .and_then(Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 覆盖写入 `[workspace].members`（保留 `[workspace]` 其他键与文件其余内容）。
    pub fn set_workspace_members(&mut self, members: &[String]) -> Result<(), String> {
        let table = table_mut(&mut self.doc, "workspace", false)?;
        let mut array = Array::new();
        for member in members {
            array.push(member.as_str());
        }
        set_value(table, "members", Value::Array(array))
    }

    /// 添加成员：规范化并校验整份列表后写回；返回规范化后的相对路径。
    pub fn add_workspace_member(&mut self, member: &str) -> Result<String, String> {
        let relative = normalize_member(member).map_err(|err| err.to_string())?;
        let mut members = self.workspace_members();
        members.push(relative.clone());
        let normalized = validate_workspace_members(&members).map_err(|err| err.to_string())?;
        self.set_workspace_members(&normalized)?;
        Ok(relative)
    }

    /// 按索引移除成员（保留其余顺序与注释）。
    pub fn remove_workspace_member(&mut self, index: usize) -> Result<(), String> {
        let mut members = self.workspace_members();
        if index >= members.len() {
            return Err(format!("工作区成员索引越界: {index}"));
        }
        members.remove(index);
        self.set_workspace_members(&members)
    }

    /// 工作区根不得写入应用段（防御性检查，编辑表单只暴露 members）。
    pub fn ensure_workspace_only(&self) -> Result<(), String> {
        let table = self.doc.as_table();
        for section_name in ["package", "ui", "core", "targets", "publish", "budget"] {
            if table.contains_key(section_name) {
                return Err(format!(
                    "工作区根配置不应包含 [{section_name}] 段；应用段应放在成员配置中"
                ));
            }
        }
        section(&self.doc, "workspace")
            .ok_or_else(|| "工作区根配置缺少 [workspace] 段".to_string())?;
        // 成员列表可缺失（空列表）；CLI 校验会报告 E_WS_0001，由编辑页展示诊断。
        Ok(())
    }
}
