//! 工程配置保存协调：工程代次 + 保存令牌，阻止过期保存结果覆盖已切换/关闭的工程状态。

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveKind {
    Project,
    Plugin,
}

/// 保存开始时捕获的工程代次、保存令牌、目标路径与种类。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveTicket {
    pub generation: u64,
    pub token: u64,
    pub kind: SaveKind,
    pub path: PathBuf,
}

/// 共享保存锁：同一时刻仅一个保存任务；切换/打开/关闭工程调用 `invalidate` 使旧结果失效。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SaveGate {
    generation: u64,
    token: u64,
    saving: bool,
    kind: Option<SaveKind>,
}

impl SaveGate {
    pub fn saving(&self) -> bool {
        self.saving
    }

    pub fn active_kind(&self) -> Option<SaveKind> {
        self.kind
    }

    pub fn begin(&mut self, kind: SaveKind, path: &Path) -> Option<SaveTicket> {
        if self.saving {
            return None;
        }
        self.saving = true;
        self.kind = Some(kind);
        self.token = self.token.wrapping_add(1);
        Some(SaveTicket {
            generation: self.generation,
            token: self.token,
            kind,
            path: path.to_path_buf(),
        })
    }

    pub fn is_current(&self, ticket: &SaveTicket) -> bool {
        self.saving
            && self.generation == ticket.generation
            && self.token == ticket.token
            && self.kind == Some(ticket.kind)
    }

    pub fn finish(&mut self, ticket: &SaveTicket) -> bool {
        if !self.is_current(ticket) {
            return false;
        }
        self.saving = false;
        self.kind = None;
        true
    }

    /// 工程被打开/切换/关闭：递增代次并释放保存锁，旧保存结果一律忽略。
    pub fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.saving = false;
        self.kind = None;
    }
}

/// 异步请求开始时捕获的工程代次与请求序号。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestStamp {
    pub generation: u64,
    pub request: u64,
}

/// 异步结果相对当前状态的新鲜度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    Current,
    StaleProject,
    StaleRequest,
}

/// 工程切换优先判定：即使请求序号碰巧相同，旧工程的回应也不得落到新工程上。
pub fn freshness(stamp: RequestStamp, generation: u64, request: u64) -> Freshness {
    if stamp.generation != generation {
        Freshness::StaleProject
    } else if stamp.request != request {
        Freshness::StaleRequest
    } else {
        Freshness::Current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freshness_distinguishes_project_switch_and_newer_request() {
        let stamp = RequestStamp {
            generation: 3,
            request: 7,
        };
        assert_eq!(freshness(stamp, 3, 7), Freshness::Current);
        assert_eq!(freshness(stamp, 4, 7), Freshness::StaleProject);
        assert_eq!(freshness(stamp, 4, 8), Freshness::StaleProject);
        assert_eq!(freshness(stamp, 3, 8), Freshness::StaleRequest);
    }

    #[test]
    fn begin_serializes_and_captures_generation_path_kind() {
        let mut gate = SaveGate::default();
        let path = Path::new("/tmp/project/polypack.toml");
        let first = gate.begin(SaveKind::Project, path).expect("首次保存可开始");
        assert_eq!(first.generation, 0);
        assert_eq!(first.kind, SaveKind::Project);
        assert_eq!(first.path, path);
        assert!(gate.saving());
        assert_eq!(gate.active_kind(), Some(SaveKind::Project));
        assert!(
            gate.begin(SaveKind::Plugin, path).is_none(),
            "并发保存必须被拒绝"
        );
        assert!(gate.is_current(&first));
        assert!(gate.finish(&first));
        assert!(!gate.saving());
        assert!(!gate.finish(&first), "重复完成不得再次生效");
        let second = gate
            .begin(SaveKind::Plugin, path)
            .expect("释放后可再次保存");
        assert_eq!(second.generation, first.generation);
        assert_ne!(second.token, first.token);
        assert_eq!(second.kind, SaveKind::Plugin);
        assert!(!gate.is_current(&first), "旧令牌不再当前");
        assert!(!gate.finish(&first));
        assert!(gate.saving(), "过期完成不得释放新保存的锁");
        assert_eq!(gate.active_kind(), Some(SaveKind::Plugin));
    }

    #[test]
    fn invalidate_makes_inflight_save_stale_and_advances_generation() {
        let mut gate = SaveGate::default();
        let path = Path::new("/tmp/a/polypack.toml");
        let old = gate.begin(SaveKind::Project, path).unwrap();
        gate.invalidate();
        assert!(!gate.saving());
        assert_eq!(gate.active_kind(), None);
        assert!(!gate.is_current(&old));
        assert!(!gate.finish(&old), "切换工程后旧保存结果必须被忽略");
        let fresh = gate.begin(SaveKind::Project, path).unwrap();
        assert_eq!(fresh.generation, old.generation.wrapping_add(1));
        assert!(gate.is_current(&fresh));
        assert!(gate.finish(&fresh));
    }
}
