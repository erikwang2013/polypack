//! 引导服务层测试：宿主推荐、可选目标、探测状态、缺失优先级与完成持久化。

use std::path::{Path, PathBuf};

use polypack_gui_gtk::doctor::{ProbeFound, ProbeItem};
use polypack_gui_gtk::onboarding::{self, ProbeStatus};
use polypack_gui_gtk::settings::{self, Settings};
use polypack_gui_gtk::targets::{TargetInfo, TargetsCatalog};

fn missing_probe(id: &str, required_for: &[&str]) -> ProbeItem {
    ProbeItem {
        id: id.to_string(),
        found: None,
        required_for: required_for
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
        note: None,
    }
}

fn found_probe(id: &str) -> ProbeItem {
    ProbeItem {
        id: id.to_string(),
        found: Some(ProbeFound {
            id: id.to_string(),
            path: "/usr/bin/tool".into(),
            version: "1.0".into(),
        }),
        required_for: vec!["linux".into()],
        note: None,
    }
}

fn target_info(id: &str, hosts: &[&str]) -> TargetInfo {
    TargetInfo {
        id: id.into(),
        tier: 1,
        format: String::new(),
        runtime: String::new(),
        hosts: hosts.iter().map(|host| (*host).to_string()).collect(),
        verify: Vec::new(),
        publish: Vec::new(),
        required_probes: Vec::new(),
        bridge: None,
        builder: None,
        experimental: false,
        ui: Vec::new(),
    }
}

#[test]
fn recommendations_follow_host_and_android_readiness() {
    assert_eq!(onboarding::host_os(), std::env::consts::OS);
    assert_eq!(
        onboarding::recommended_targets("linux", &[]),
        vec!["linux".to_string(), "web".to_string()]
    );
    assert_eq!(
        onboarding::recommended_targets("macos", &[]),
        vec!["macos".to_string(), "web".to_string()]
    );
    assert_eq!(
        onboarding::recommended_targets("windows", &["android".to_string()]),
        vec![
            "windows".to_string(),
            "web".to_string(),
            "android".to_string()
        ]
    );
    assert_eq!(onboarding::catalog_host_token("windows"), "win");
    assert!(onboarding::host_capable_targets("linux").contains(&"android".to_string()));
    assert!(onboarding::host_capable_targets("macos").contains(&"ios".to_string()));
}

#[test]
fn selectable_targets_and_default_checked() {
    let declared = vec!["linux".to_string(), "web".to_string()];
    assert_eq!(
        onboarding::selectable_targets(&declared, None, "linux"),
        declared
    );
    let recommended = onboarding::recommended_targets("linux", &[]);
    assert_eq!(
        onboarding::default_checked(&declared, &recommended),
        vec!["linux", "web"]
    );
    assert_eq!(
        onboarding::default_checked(&["watchos".to_string()], &recommended),
        vec!["watchos"]
    );
    assert!(onboarding::default_checked(&[], &recommended).is_empty());

    let catalog = TargetsCatalog {
        count: 3,
        headless: false,
        tier: None,
        targets: vec![
            target_info("linux", &["linux"]),
            target_info("web", &["linux", "macos"]),
            target_info("ios", &["macos"]),
        ],
    };
    assert_eq!(
        onboarding::selectable_targets(&[], Some(&catalog), "linux"),
        vec!["linux", "web"]
    );
    assert_eq!(
        onboarding::selectable_targets(&[], Some(&catalog), "macos"),
        vec!["web", "ios"]
    );
    assert!(onboarding::selectable_targets(&[], None, "linux").is_empty());
}

#[test]
fn probe_status_and_missing_priority() {
    assert_eq!(
        onboarding::probe_status(&found_probe("rust"), "linux"),
        ProbeStatus::Found
    );
    assert_eq!(
        onboarding::probe_status(&missing_probe("emsdk", &["web"]), "linux"),
        ProbeStatus::Missing
    );
    assert_eq!(
        onboarding::probe_status(&missing_probe("xcode", &["ios", "macos"]), "linux"),
        ProbeStatus::Optional
    );
    assert_eq!(
        onboarding::probe_status(&missing_probe("xcode", &["ios", "macos"]), "macos"),
        ProbeStatus::Missing
    );
    assert_eq!(
        onboarding::probe_status(&missing_probe("custom", &[]), "linux"),
        ProbeStatus::Missing
    );

    let probes = vec![
        found_probe("rust"),
        missing_probe("qnx-sdp", &["qnx"]),
        missing_probe("emsdk", &["web"]),
        missing_probe("xcode", &["ios", "macos"]),
        missing_probe("android-sdk", &["android"]),
    ];
    assert_eq!(
        onboarding::missing_priority(&probes, "linux"),
        vec!["android-sdk", "emsdk", "xcode", "qnx-sdp"]
    );
}

#[test]
fn install_command_descriptions_and_finish() {
    let emsdk = "未找到 emsdk（git clone https://github.com/emscripten-core/emsdk 后 ./emsdk install latest）";
    assert_eq!(
        onboarding::extract_install_command(emsdk).as_deref(),
        Some("git clone https://github.com/emscripten-core/emsdk")
    );
    assert_eq!(
        onboarding::extract_install_command("未找到 QNX：`source qnxsdp-env.sh` 或设变量")
            .as_deref(),
        Some("source qnxsdp-env.sh")
    );
    assert!(onboarding::extract_install_command("仅 macOS 宿主（本机无 xcodebuild）").is_none());

    for id in [
        "rust",
        "android-sdk",
        "android-ndk",
        "harmonyos-sdk",
        "xcode",
        "msvc",
        "emsdk",
        "qnx-sdp",
        "node",
        "vite",
        "java",
    ] {
        let (zh, en) = onboarding::probe_description(id).expect("探测器说明存在");
        assert!(!zh.is_empty() && !en.is_empty());
    }
    assert!(onboarding::probe_description("nope").is_none());
    let (zh, en) = onboarding::target_description("web").expect("Web 说明存在");
    assert!(zh.contains("静态站点") && en.contains("static site"));
    assert_eq!(onboarding::target_label("macos"), "macOS");
    assert_eq!(
        onboarding::artifacts_dir(Path::new("/work/demo")),
        PathBuf::from("/work/demo/.polypack/packages")
    );

    let dir =
        std::env::temp_dir().join(format!("polypack-gtk-onboarding-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.json");
    let mut settings = Settings::default();
    assert!(!settings.onboarding_done);
    onboarding::finish_onboarding(&path, &mut settings).expect("持久化成功");
    assert!(settings.onboarding_done);
    assert!(settings::load(&path).onboarding_done);
    let _ = std::fs::remove_dir_all(&dir);
}
