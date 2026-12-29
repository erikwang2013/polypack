use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use polypack_gui_gtk::plugins::{effective_state_dir, read_installed, relative_to_root};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "polypack-gtk-plugins-{tag}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("临时目录可创建");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn state_listing_reads_state_json_and_installed_entries_honestly() {
    let dir = TempDir::new("state");
    let empty = read_installed(&dir.path.join("missing"));
    assert!(empty.state.is_none() && empty.state_error.is_none() && empty.plugins.is_empty());

    let dir = TempDir::new("state-full");
    std::fs::write(
        dir.path.join("state.json"),
        r#"{"index_sequence":7,"index_digest":"idxdigest","revocations_sequence":3,"revocations_digest":"revdigest"}"#,
    )
    .unwrap();
    let good_dir = dir.path.join("plugins/dev.polypack.example/1.0.0");
    std::fs::create_dir_all(&good_dir).unwrap();
    std::fs::write(good_dir.join("plugin.wasm"), b"wasm").unwrap();
    std::fs::write(
        good_dir.join("entry.json"),
        r#"{"id":"dev.polypack.example","name":"Example","summary":"Sum","version":"1.0.0","artifact":{"url":"file:///x","sri":"blake3-abc","size":4},"publisher":{"key_id":"ed25519:key","display_name":"Acme"},"status":"active"}"#,
    )
    .unwrap();
    let missing_entry = dir.path.join("plugins/dev.missing/1.0.0");
    std::fs::create_dir_all(&missing_entry).unwrap();
    std::fs::write(missing_entry.join("plugin.wasm"), b"wasm").unwrap();
    let missing_wasm = dir.path.join("plugins/dev.nowasm/1.0.0");
    std::fs::create_dir_all(&missing_wasm).unwrap();
    std::fs::write(
        missing_wasm.join("entry.json"),
        r#"{"id":"dev.nowasm","version":"1.0.0","artifact":{"sri":"blake3-def"}}"#,
    )
    .unwrap();

    let listing = read_installed(&dir.path);
    let state = listing.state.as_ref().unwrap();
    assert_eq!(state.index_sequence, 7);
    assert_eq!(state.revocations_sequence, 3);
    assert_eq!(state.index_digest, "idxdigest");
    assert!(listing.state_error.is_none());
    assert_eq!(listing.plugins.len(), 2, "{:?}", listing.plugins);
    assert_eq!(listing.plugins[0].id, "dev.nowasm");
    assert!(!listing.plugins[0].artifact_present);
    let good = &listing.plugins[1];
    assert_eq!(good.id, "dev.polypack.example");
    assert_eq!(good.name, "Example");
    assert_eq!(good.summary, "Sum");
    assert_eq!(good.publisher, "ed25519:key");
    assert_eq!(good.publisher_name, "Acme");
    assert_eq!(good.sri, "blake3-abc");
    assert_eq!(good.status, "active");
    assert!(good.artifact_present);
    assert!(
        good.install_dir()
            .ends_with("plugins/dev.polypack.example/1.0.0")
    );
    assert!(
        listing.warnings.iter().any(|w| w.contains("entry.json")),
        "{:?}",
        listing.warnings
    );
    assert!(
        listing.warnings.iter().any(|w| w.contains("plugin.wasm")),
        "{:?}",
        listing.warnings
    );

    std::fs::write(dir.path.join("state.json"), "not-json").unwrap();
    let garbled = read_installed(&dir.path);
    assert!(garbled.state.is_none());
    assert!(
        garbled
            .state_error
            .as_deref()
            .unwrap()
            .contains("state.json")
    );

    let root = Path::new("/proj");
    assert_eq!(
        effective_state_dir(Some(root), ""),
        PathBuf::from("/proj/.polypack/plugin-index")
    );
    assert_eq!(
        effective_state_dir(Some(root), ".state"),
        PathBuf::from("/proj/.state")
    );
    assert_eq!(
        effective_state_dir(Some(root), "/abs/state"),
        PathBuf::from("/abs/state")
    );
    assert_eq!(
        effective_state_dir(None, "rel/state"),
        PathBuf::from("rel/state")
    );
    assert_eq!(
        relative_to_root(root, Path::new("/proj/plugins/a.wasm")),
        "plugins/a.wasm"
    );
    assert_eq!(
        relative_to_root(root, Path::new("/elsewhere/a.wasm")),
        "/elsewhere/a.wasm"
    );
}
