//! 保存闸门：先写同目录唯一临时文件并经 sidecar 校验，通过后原子替换原配置。

use std::path::Path;

use super::doc::{RawParseError, parse_toml};

/// 校验诊断（同 CLI `Diagnostic`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveIssue {
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
}

impl From<crate::project::ConfigError> for SaveIssue {
    fn from(error: crate::project::ConfigError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            hint: error.hint,
        }
    }
}

/// 注入校验器返回的结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationReport {
    Valid,
    Invalid(Vec<SaveIssue>),
}

/// 保存失败原因。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    Parse(RawParseError),
    Invalid(Vec<SaveIssue>),
    Validation(String),
    Io(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(err) => write!(f, "TOML 语法错误（{err}）"),
            Self::Invalid(issues) => {
                let first = issues
                    .first()
                    .map(|issue| issue.message.as_str())
                    .unwrap_or("配置校验未通过");
                write!(f, "配置校验未通过：{first}")
            }
            Self::Validation(message) => write!(f, "无法校验配置：{message}"),
            Self::Io(message) => write!(f, "写入配置失败：{message}"),
        }
    }
}

impl std::error::Error for SaveError {}

/// 临时文件清理守卫：未成功替换前离开作用域即删除。
struct TempGuard {
    path: std::path::PathBuf,
    armed: bool,
}

impl TempGuard {
    fn new(path: std::path::PathBuf) -> Self {
        Self { path, armed: true }
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// 校验候选文本并保存：
/// 1. 语法解析失败直接返回 `Parse`（带行列）；
/// 2. 写入配置同目录唯一临时文件（create_new + fsync，保持相对路径基准与权限）；
/// 3. 调 `validator(临时文件)`：无效则清理临时文件、原文件不动；
/// 4. 有效则同目录 rename 原子替换原配置并 fsync 父目录。
pub fn save_validated<F>(config_path: &Path, candidate: &str, validator: F) -> Result<(), SaveError>
where
    F: FnOnce(&Path) -> Result<ValidationReport, String>,
{
    let _doc = parse_toml(candidate).map_err(SaveError::Parse)?;
    let temp = crate::fsutil::write_temp(config_path, candidate.as_bytes(), None)
        .map_err(|err| SaveError::Io(format!("无法写入临时文件：{err}")))?;
    let mut guard = TempGuard::new(temp.clone());
    match validator(&temp) {
        Ok(ValidationReport::Valid) => {}
        Ok(ValidationReport::Invalid(issues)) => return Err(SaveError::Invalid(issues)),
        Err(message) => return Err(SaveError::Validation(message)),
    }
    crate::fsutil::commit_temp(&temp, config_path).map_err(|err| {
        SaveError::Io(format!("无法替换配置文件 {}：{err}", config_path.display()))
    })?;
    guard.armed = false;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validator_sees_hidden_unique_temp_in_config_dir() {
        let dir = std::env::temp_dir().join(format!(
            "polypack-save-temp-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("polypack.toml");
        let mut seen = None;
        save_validated(&config, "name = 'demo'\n", |temp| {
            let name = temp.file_name().unwrap().to_string_lossy().to_string();
            assert_eq!(temp.parent(), Some(dir.as_path()));
            assert!(name.starts_with('.') && name.ends_with(".tmp"), "{name}");
            seen = Some(temp.to_path_buf());
            Ok(ValidationReport::Valid)
        })
        .unwrap();
        assert!(!seen.unwrap().exists(), "提交后临时文件应已替换");
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "name = 'demo'\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
