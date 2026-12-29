//! 原始 TOML 装载与保注释补丁的底层工具。

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, Value};

use super::offset_to_line_col;

/// 配置种类：工作区根（只有 schema + `[workspace]`）或单应用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    App,
    Workspace,
}

/// TOML 语法错误（1 起行列）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawParseError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl std::fmt::Display for RawParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "第 {} 行，第 {} 列：{}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for RawParseError {}

/// 解析 TOML 文本（语法错误携带行列）。
pub fn parse_toml(text: &str) -> Result<DocumentMut, RawParseError> {
    text.parse::<DocumentMut>()
        .map_err(|err: toml_edit::TomlError| {
            let (line, column) = match err.span() {
                Some(span) => offset_to_line_col(text, span.start),
                None => (1, 1),
            };
            RawParseError {
                line,
                column,
                message: err.message().to_string(),
            }
        })
}

/// 打开的配置文件：保留原始字节与 `toml_edit` 文档。
#[derive(Debug, Clone)]
pub struct ProjectDoc {
    pub path: PathBuf,
    pub original: String,
    pub doc: DocumentMut,
}

impl ProjectDoc {
    /// 从文件加载（保留注释、键序、空白与未知键）。
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("无法读取配置 {}：{err}", path.display()))?;
        let doc = parse_toml(&text)
            .map_err(|err| format!("配置文件 {} 解析失败：{}", path.display(), err))?;
        Ok(Self {
            path: path.to_path_buf(),
            original: text,
            doc,
        })
    }

    /// 从文本构建（原始 TOML 模式切换表单时用）。
    pub fn from_text(path: &Path, text: &str) -> Result<Self, RawParseError> {
        let doc = parse_toml(text)?;
        Ok(Self {
            path: path.to_path_buf(),
            original: text.to_string(),
            doc,
        })
    }

    /// 序列化当前文档（保留所有未编辑的字节 / 注释）。
    pub fn to_text(&self) -> String {
        self.doc.to_string()
    }

    /// 判定当前文档是否为工作区根（与 CLI `is_workspace_root` / `project::summarize` 同口径：
    /// 顶层 `[workspace]` 表且没有 `[package]`；`[workspace]` 可与 `[ui]` 共存但随后校验会报错）。
    pub fn kind(&self) -> DocKind {
        let table = self.doc.as_table();
        let has_workspace = matches!(
            table.get("workspace"),
            Some(Item::Table(_)) | Some(Item::Value(Value::InlineTable(_)))
        );
        if has_workspace && !table.contains_key("package") {
            DocKind::Workspace
        } else {
            DocKind::App
        }
    }

    /// 配置文件所在目录（relative 路径的解析基准）。
    pub fn root(&self) -> PathBuf {
        self.path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("/"))
            .to_path_buf()
    }
}

pub(crate) fn section<'a>(doc: &'a DocumentMut, name: &str) -> Option<&'a Table> {
    doc.as_table().get(name).and_then(Item::as_table)
}

/// 取或建顶层表；`implicit` 用于只承载子表的 `[targets]` 容器。
pub(crate) fn table_mut<'a>(
    doc: &'a mut DocumentMut,
    name: &str,
    implicit: bool,
) -> Result<&'a mut Table, String> {
    let root = doc.as_table_mut();
    if !root.contains_key(name) {
        let mut table = Table::new();
        if implicit {
            table.set_implicit(true);
        }
        root.insert(name, Item::Table(table));
    }
    match root.get_mut(name) {
        Some(Item::Table(table)) => Ok(table),
        Some(_) => Err(format!("[{name}] 不是 TOML 表")),
        None => unreachable!("上一步已确保表存在"),
    }
}

pub(crate) fn get_str(table: &Table, key: &str) -> Option<String> {
    table.get(key).and_then(Item::as_str).map(str::to_string)
}

pub(crate) fn get_u64(table: &Table, key: &str) -> Option<u64> {
    table
        .get(key)
        .and_then(Item::as_integer)
        .and_then(|value| u64::try_from(value).ok())
}

pub(crate) fn get_u32(table: &Table, key: &str) -> Option<u32> {
    get_u64(table, key).and_then(|value| u32::try_from(value).ok())
}

/// 设置键值：旧值存在时保留其 `decor`（前置空白 / 行尾注释），只替换值本身。
pub(crate) fn set_value(table: &mut Table, key: &str, mut value: Value) -> Result<(), String> {
    if let Some(existing) = table.get_mut(key) {
        match existing {
            Item::Value(old) => {
                *value.decor_mut() = old.decor().clone();
                *old = value;
            }
            _ => return Err(format!("键 {key} 不是标量值")),
        }
    } else {
        table.insert(key, Item::Value(value));
    }
    Ok(())
}

pub(crate) fn remove_key(doc: &mut DocumentMut, section_name: &str, key: &str) {
    if let Some(Item::Table(table)) = doc.as_table_mut().get_mut(section_name) {
        table.remove(key);
    }
}
