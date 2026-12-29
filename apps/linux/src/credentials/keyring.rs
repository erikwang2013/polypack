//! 系统钥匙串访问：service 固定 `polypack`，account = 凭据档案名。
//!
//! 机密值只经此模块写入/读取，界面与日志永不打印值本身。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use keyring::Entry;

/// 钥匙串 service 名（与 CLI 约定一致）。
pub const SERVICE: &str = "polypack";
/// 可用性探测账号（只读不写）。
pub const PROBE_ACCOUNT: &str = "polypack-probe";
/// Vault token 存放账号（不属于签名档案名）。
pub const VAULT_TOKEN_ACCOUNT: &str = "vault-token";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyringError {
    Unavailable(String),
    NotFound,
    Other(String),
}

/// 钥匙串探测结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyringAvailability {
    Available,
    Unavailable(String),
}

/// 可替换的钥匙串后端（生产走系统 Secret Service，测试用内存实现）。
pub trait KeyringBackend {
    fn probe(&self) -> KeyringAvailability;
    fn get(&self, account: &str) -> Result<String, KeyringError>;
    fn set(&self, account: &str, value: &str) -> Result<(), KeyringError>;
    fn delete(&self, account: &str) -> Result<(), KeyringError>;
}

/// 系统钥匙串（Linux 为 Secret Service）。
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemKeyring;

impl SystemKeyring {
    fn entry(account: &str) -> Result<Entry, KeyringError> {
        Entry::new(SERVICE, account).map_err(|err| match err {
            keyring::Error::NoDefaultStore => {
                KeyringError::Unavailable("系统钥匙串不可用".to_string())
            }
            other => KeyringError::Other(other.to_string()),
        })
    }
}

impl KeyringBackend for SystemKeyring {
    fn probe(&self) -> KeyringAvailability {
        if let Err(err) = Entry::store_status() {
            return KeyringAvailability::Unavailable(err.to_string());
        }
        let entry = match Self::entry(PROBE_ACCOUNT) {
            Ok(entry) => entry,
            Err(KeyringError::Unavailable(reason)) | Err(KeyringError::Other(reason)) => {
                return KeyringAvailability::Unavailable(reason);
            }
            Err(KeyringError::NotFound) => return KeyringAvailability::Available,
        };
        match entry.get_password() {
            Ok(_) | Err(keyring::Error::NoEntry) => KeyringAvailability::Available,
            Err(err) => KeyringAvailability::Unavailable(err.to_string()),
        }
    }

    fn get(&self, account: &str) -> Result<String, KeyringError> {
        let entry = Self::entry(account)?;
        entry.get_password().map_err(|err| match err {
            keyring::Error::NoEntry => KeyringError::NotFound,
            other => KeyringError::Other(other.to_string()),
        })
    }

    fn set(&self, account: &str, value: &str) -> Result<(), KeyringError> {
        let entry = Self::entry(account)?;
        entry
            .set_password(value)
            .map_err(|err| KeyringError::Other(err.to_string()))
    }

    fn delete(&self, account: &str) -> Result<(), KeyringError> {
        let entry = Self::entry(account)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(KeyringError::Other(err.to_string())),
        }
    }
}

#[derive(Default)]
struct MemoryState {
    unavailable: Option<String>,
    entries: BTreeMap<String, String>,
    error_on_get: Option<String>,
}

impl std::fmt::Debug for MemoryState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryState")
            .field("unavailable", &self.unavailable)
            .field("entries", &self.entries.keys().collect::<Vec<_>>())
            .field("error_on_get", &self.error_on_get)
            .finish()
    }
}

/// 测试用内存钥匙串（可克隆句柄共享状态）。
#[derive(Debug, Default, Clone)]
pub struct MemoryKeyring {
    inner: Rc<RefCell<MemoryState>>,
}

impl MemoryKeyring {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn unavailable(reason: &str) -> Self {
        let keyring = Self::new();
        keyring.set_unavailable(Some(reason.to_string()));
        keyring
    }

    pub fn set_unavailable(&self, reason: Option<String>) {
        self.inner.borrow_mut().unavailable = reason;
    }

    pub fn set_error_on_get(&self, reason: Option<String>) {
        self.inner.borrow_mut().error_on_get = reason;
    }

    pub fn insert(&self, account: &str, value: &str) {
        self.inner
            .borrow_mut()
            .entries
            .insert(account.to_string(), value.to_string());
    }

    pub fn value(&self, account: &str) -> Option<String> {
        self.inner.borrow().entries.get(account).cloned()
    }
}

impl KeyringBackend for MemoryKeyring {
    fn probe(&self) -> KeyringAvailability {
        match &self.inner.borrow().unavailable {
            Some(reason) => KeyringAvailability::Unavailable(reason.clone()),
            None => KeyringAvailability::Available,
        }
    }

    fn get(&self, account: &str) -> Result<String, KeyringError> {
        let state = self.inner.borrow();
        if let Some(reason) = &state.unavailable {
            return Err(KeyringError::Unavailable(reason.clone()));
        }
        if let Some(reason) = &state.error_on_get {
            return Err(KeyringError::Other(reason.clone()));
        }
        state
            .entries
            .get(account)
            .cloned()
            .ok_or(KeyringError::NotFound)
    }

    fn set(&self, account: &str, value: &str) -> Result<(), KeyringError> {
        let mut state = self.inner.borrow_mut();
        if let Some(reason) = &state.unavailable {
            return Err(KeyringError::Unavailable(reason.clone()));
        }
        state.entries.insert(account.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), KeyringError> {
        let mut state = self.inner.borrow_mut();
        if let Some(reason) = &state.unavailable {
            return Err(KeyringError::Unavailable(reason.clone()));
        }
        state.entries.remove(account);
        Ok(())
    }
}
