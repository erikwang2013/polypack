//! 全局任务闸门：同一时刻仅允许一个长任务运行；只有匹配的令牌能释放。
//! 队列不排队，忙时明确拒绝并返回当前任务标签，由调用方提示用户。

/// 占用闸门的令牌；任务完成/取消/出错时必须调用 `TaskGate::end`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskToken {
    pub id: u64,
    pub label: String,
}

/// 闸门被占用时的拒绝对话信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskBusy {
    pub label: String,
}

/// 任务闸门（纯状态机，便于单元测试）。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TaskGate {
    next_id: u64,
    active: Option<TaskToken>,
}

impl TaskGate {
    /// 尝试开始任务；已有任务运行时返回占用标签，不改变状态。
    pub fn try_begin(&mut self, label: &str) -> Result<TaskToken, TaskBusy> {
        if let Some(active) = &self.active {
            return Err(TaskBusy {
                label: active.label.clone(),
            });
        }
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let token = TaskToken {
            id: self.next_id,
            label: label.to_string(),
        };
        self.active = Some(token.clone());
        Ok(token)
    }

    /// 释放令牌；只有与当前活动任务 id 匹配才生效（过期令牌返回 false）。
    pub fn end(&mut self, token: &TaskToken) -> bool {
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.id == token.id)
        {
            self.active = None;
            true
        } else {
            false
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn active(&self) -> Option<&TaskToken> {
        self.active.as_ref()
    }

    pub fn active_label(&self) -> Option<&str> {
        self.active.as_ref().map(|token| token.label.as_str())
    }

    pub fn snapshot(&self) -> Option<TaskToken> {
        self.active.clone()
    }
}

use crate::settings as app_settings;
use crate::ui::Ctx;

impl Ctx {
    /// 先持久化再更新内存设置；失败时内存保持旧值，调用方负责显示错误。
    pub fn update_settings(
        &self,
        mutate: impl FnOnce(&mut app_settings::Settings),
    ) -> Result<(), String> {
        let result = {
            let mut state = self.state.borrow_mut();
            let path = state.settings_path.clone();
            app_settings::update_and_persist(&path, &mut state.settings, mutate)
        };
        self.refresh();
        result
    }

    /// 设置变更：失败时回滚内存设置并弹出本地化错误。
    pub fn update_settings_or_show(
        &self,
        mutate: impl FnOnce(&mut app_settings::Settings),
    ) -> bool {
        match self.update_settings(mutate) {
            Ok(()) => true,
            Err(err) => {
                let heading = self.tr("error.title");
                let body = self
                    .t_or(
                        "settings.persist_failed",
                        "保存设置失败：{err}",
                        "Failed to save settings: {err}",
                    )
                    .replace("{err}", &err);
                self.show_message(&heading, &body);
                false
            }
        }
    }

    /// 是否有任何进行中的任务（闸门、流式登记表或全局一次性任务）。
    pub fn has_active_tasks(&self) -> bool {
        self.state.borrow().task_gate.is_active()
            || !self.cancels.is_empty()
            || !crate::cancel::oneshot_is_empty()
    }

    /// 启动长任务：占用全局闸门并记录未完成任务；忙时弹出本地化提示并返回 `None`。
    pub fn begin_task(&self, label: &str) -> Option<TaskToken> {
        let mut state = self.state.borrow_mut();
        let token = match state.task_gate.try_begin(label) {
            Ok(token) => token,
            Err(busy) => {
                drop(state);
                let heading = self.t_or(
                    "task.busy_title",
                    "已有任务在运行",
                    "A task is already running",
                );
                let body = self
                    .t_or(
                        "task.busy_body",
                        "已有任务在运行：{label}。请在任务坞完成或取消后再试。",
                        "Another task is running: {label}. Finish or cancel it in the Task Dock, then try again.",
                    )
                    .replace("{label}", &busy.label);
                self.show_message(&heading, &body);
                return None;
            }
        };
        let path = state.settings_path.clone();
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let stored = app_settings::update_and_persist(&path, &mut state.settings, |settings| {
            app_settings::begin_last_task(settings, &token.label, now_unix);
        });
        state.last_task_notice = None;
        drop(state);
        if let Err(err) = stored {
            crate::applog::record_gui(&format!("last task persist failed: {err}"));
        }
        self.refresh();
        Some(token)
    }

    /// 释放长任务闸门；过期令牌不生效，也不清除其他任务的未完成记录。
    pub fn end_task(&self, token: &TaskToken) {
        let mut state = self.state.borrow_mut();
        if !state.task_gate.end(token) {
            return;
        }
        let path = state.settings_path.clone();
        let result = app_settings::update_and_persist(&path, &mut state.settings, |settings| {
            app_settings::finish_last_task(settings, &token.label);
        });
        drop(state);
        if let Err(err) = result {
            crate::applog::record_gui(&format!("last task clear failed: {err}"));
        }
        self.refresh();
    }

    /// 依赖工程配置的任务启动前检查：未保存或保存中则提示并拒绝。
    pub fn require_saved_project(&self) -> bool {
        let guard = {
            let state = self.state.borrow();
            config_guard(state.project_dirty, state.project_save.saving())
        };
        match guard {
            ConfigGuard::Ready => true,
            ConfigGuard::Dirty => {
                let heading = self.t_or(
                    "task.config_dirty_title",
                    "请先保存或放弃工程修改",
                    "Save or discard project changes first",
                );
                let body = self.t_or(
                    "task.config_dirty_body",
                    "当前工程有未保存的修改。运行依赖配置的任务前，请在「项目」页保存或放弃修改，以免使用磁盘上的旧配置。",
                    "The current project has unsaved changes. Save or discard them on the Project page before running a task that reads the config, so stale config is not used.",
                );
                self.show_message(&heading, &body);
                false
            }
            ConfigGuard::Saving => {
                let heading = self.t_or(
                    "task.config_saving_title",
                    "工程正在保存",
                    "Project is saving",
                );
                let body = self.t_or(
                    "task.config_saving_body",
                    "正在保存当前工程，请等待保存完成后再试。",
                    "The current project is being saved. Wait for the save to finish and try again.",
                );
                self.show_message(&heading, &body);
                false
            }
        }
    }

    pub fn project_generation(&self) -> u64 {
        self.state.borrow().project_generation
    }

    pub fn project_is_current(&self, generation: u64) -> bool {
        self.state.borrow().project_generation == generation
    }
}

/// 依赖工程配置的任务启动前检查结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigGuard {
    Ready,
    Dirty,
    Saving,
}

/// 保存优先于未保存修改；两者都阻止读取磁盘上的旧配置。
pub fn config_guard(project_dirty: bool, project_saving: bool) -> ConfigGuard {
    if project_saving {
        ConfigGuard::Saving
    } else if project_dirty {
        ConfigGuard::Dirty
    } else {
        ConfigGuard::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_allows_one_active_task_and_reports_busy_label() {
        let mut gate = TaskGate::default();
        assert!(!gate.is_active());
        let first = gate.try_begin("构建").expect("首个任务可开始");
        assert_eq!(first.label, "构建");
        assert!(gate.is_active());
        assert_eq!(gate.active_label(), Some("构建"));
        let busy = gate.try_begin("校验").expect_err("并发任务必须被拒绝");
        assert_eq!(busy.label, "构建");
        assert_eq!(gate.active().map(|t| t.id), Some(first.id));
        assert!(gate.end(&first));
        assert!(!gate.is_active());
        let second = gate.try_begin("校验").expect("释放后可开始");
        assert_ne!(second.id, first.id);
        assert_eq!(gate.active_label(), Some("校验"));
    }

    #[test]
    fn stale_token_cannot_release_newer_task_and_double_end_fails() {
        let mut gate = TaskGate::default();
        let old = gate.try_begin("发布").unwrap();
        assert!(gate.end(&old));
        assert!(!gate.end(&old), "重复释放必须无效");
        let new = gate.try_begin("发布").unwrap();
        let stale = TaskToken {
            id: old.id,
            label: old.label.clone(),
        };
        assert!(!gate.end(&stale), "旧令牌不得释放新任务");
        assert!(gate.is_active());
        assert_eq!(gate.active().map(|t| t.id), Some(new.id));
        assert!(gate.end(&new));
        assert!(!gate.is_active());
    }

    #[test]
    fn config_guard_blocks_dirty_and_saving() {
        assert_eq!(config_guard(false, false), ConfigGuard::Ready);
        assert_eq!(config_guard(true, false), ConfigGuard::Dirty);
        assert_eq!(config_guard(false, true), ConfigGuard::Saving);
        assert_eq!(config_guard(true, true), ConfigGuard::Saving);
    }
}
