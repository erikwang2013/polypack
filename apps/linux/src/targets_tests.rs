//! targets 纯函数测试（独立文件以保持单文件 <500 行）。

use crate::targets::*;
use serde_json::Value;

#[cfg(test)]
mod cases {
    use super::*;

    const SAMPLE: &str = concat!(
        r#"{"count":2,"event":"targets","headless":false,"tier":null}"#,
        "\n",
        r#"{"bridge":"uniffi","builder":"android-aapt2","event":"target","experimental":false,"format":"aab","hosts":["win","linux","macos"],"id":"android","publish":["google-play"],"required_probes":["rust","android-sdk","android-ndk"],"runtime":"native","tier":1,"ui":["react-native"],"verify":["apksigner-verify","bundletool-validate"]}"#,
        "\n",
        r#"{"bridge":"tauri-ipc","builder":"linux-appimage","event":"target","experimental":false,"format":"appimage","hosts":["linux"],"id":"linux","publish":[],"required_probes":["rust"],"runtime":"native","tier":1,"ui":["react-dom"],"verify":["appimage-structure","appstream-validate"]}"#,
        "\n",
        "garbage\n",
    );

    #[test]
    fn parses_real_shaped_targets_stream() {
        let catalog = TargetsCatalog::parse_stdout(SAMPLE).expect("可解析");
        assert_eq!(catalog.count, 2);
        assert_eq!(catalog.targets.len(), 2);
        assert!(!catalog.headless);
        assert_eq!(catalog.tier, None);
        let linux = catalog.targets.iter().find(|t| t.id == "linux").unwrap();
        assert_eq!(linux.tier, 1);
        assert_eq!(linux.format, "appimage");
        assert_eq!(linux.hosts, vec!["linux".to_string()]);
        assert_eq!(
            linux.verify,
            vec![
                "appimage-structure".to_string(),
                "appstream-validate".to_string()
            ]
        );
        assert_eq!(linux.builder.as_deref(), Some("linux-appimage"));
        assert_eq!(linux.bridge.as_deref(), Some("tauri-ipc"));
        assert_eq!(linux.runtime, "native");
        assert!(!linux.experimental);
        let android = catalog.targets.iter().find(|t| t.id == "android").unwrap();
        assert_eq!(android.publish, vec!["google-play".to_string()]);
        assert_eq!(android.required_probes.len(), 3);
        assert_eq!(android.ui, vec!["react-native".to_string()]);
    }

    #[test]
    fn header_only_or_empty_handled() {
        let empty = TargetsCatalog::parse_stdout("junk\n");
        assert!(empty.is_none());
        let header = TargetsCatalog::parse_stdout(
            r#"{"count":0,"event":"targets","headless":true,"tier":6}"#,
        )
        .unwrap();
        assert_eq!(header.count, 0);
        assert!(header.headless);
        assert_eq!(header.tier, Some(6));
        assert!(header.targets.is_empty());
    }

    #[test]
    fn live_targets_if_sidecar_present() {
        let Ok(sidecar) = Sidecar::locate() else {
            return;
        };
        let catalog = TargetsCatalog::run(&sidecar, None, false, &BTreeMap::new(), &[])
            .expect("targets 可运行");
        assert!(catalog.count >= catalog.targets.len().min(1));
        assert!(!catalog.targets.is_empty());
        let linux = catalog.targets.iter().find(|target| target.id == "linux");
        assert!(linux.is_some(), "真实目标表应包含 linux");
        let filtered = TargetsCatalog::run(&sidecar, Some(1), false, &BTreeMap::new(), &[])
            .expect("tier 筛选可运行");
        assert!(filtered.targets.iter().all(|target| target.tier == 1));
        assert_eq!(filtered.tier, Some(1));
        assert!(filtered.count <= catalog.count);
    }
    fn sample_target(id: &str, hosts: &[&str], verify: &[&str], publish: &[&str]) -> TargetInfo {
        TargetInfo {
            id: id.into(),
            tier: 1,
            format: "appimage".into(),
            runtime: "native".into(),
            hosts: hosts.iter().map(|h| (*h).to_string()).collect(),
            verify: verify.iter().map(|v| (*v).to_string()).collect(),
            publish: publish.iter().map(|p| (*p).to_string()).collect(),
            required_probes: vec!["rust".into()],
            bridge: Some("tauri-ipc".into()),
            builder: Some("linux-appimage".into()),
            experimental: false,
            ui: Vec::new(),
        }
    }

    fn doctor_with_ready(targets: &[(&str, bool, &[&str], &str)]) -> DoctorReport {
        use crate::doctor::{ProbeFound, ProbeItem, TargetGap};
        DoctorReport {
            probes: vec![
                ProbeItem {
                    id: "rust".into(),
                    found: Some(ProbeFound {
                        id: "rust".into(),
                        path: "/bin/rustc".into(),
                        version: "1".into(),
                    }),
                    required_for: vec!["linux".into(), "web".into()],
                    note: None,
                },
                ProbeItem {
                    id: "android-sdk".into(),
                    found: None,
                    required_for: vec!["android".into()],
                    note: None,
                },
            ],
            targets: targets
                .iter()
                .map(|(id, ready, missing, source)| TargetGap {
                    id: (*id).into(),
                    ready: *ready,
                    missing: missing.iter().map(|m| (*m).to_string()).collect(),
                    source: Some((*source).into()),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn readiness_uses_gap_and_probe_required_for_without_doctor_unknown() {
        let linux = sample_target("linux", &["linux"], &["verify"], &[]);
        let mut android = sample_target("android", &["linux"], &[], &["google-play"]);
        android.required_probes = vec!["rust".into(), "android-sdk".into()];
        let doctor = doctor_with_ready(&[("linux", true, &[], "builtin")]);
        assert_eq!(target_readiness(&linux, None), TargetReadiness::Unknown);
        assert_eq!(
            target_readiness(&linux, Some(&doctor)),
            TargetReadiness::Ready
        );
        // 无 gap 行时按 required_for 反查 android-sdk 缺失。
        assert_eq!(
            target_readiness(&android, Some(&doctor)),
            TargetReadiness::NotReady(vec!["android-sdk".into()])
        );
        let mut missing = sample_target("unknown", &["linux"], &[], &[]);
        missing.required_probes.clear();
        assert_eq!(
            target_readiness(&missing, Some(&doctor)),
            TargetReadiness::Unknown
        );
        assert_eq!(
            target_readiness(
                &linux,
                Some(&doctor_with_ready(&[(
                    "linux",
                    false,
                    &["rust"],
                    "builtin"
                )]))
            ),
            TargetReadiness::NotReady(vec!["rust".into()])
        );
    }

    #[test]
    fn filters_cover_host_readiness_verify_publish_experimental_plugin_and_search() {
        let linux = sample_target("linux", &["linux"], &["v"], &[]);
        let ios = sample_target("ios", &["macos"], &[], &["appstore"]);
        let mut plugin = sample_target("watch", &["linux"], &[], &[]);
        plugin.experimental = true;
        let filters = TargetFilters {
            host_compatible_only: true,
            ..Default::default()
        };
        assert!(matches_filters(
            &linux,
            &filters,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        assert!(!matches_filters(
            &ios,
            &filters,
            &TargetReadiness::Unknown,
            false,
            "linux"
        ));
        let verify = TargetFilters {
            has_verify: true,
            ..Default::default()
        };
        assert!(matches_filters(
            &linux,
            &verify,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        assert!(!matches_filters(
            &ios,
            &verify,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        let publish = TargetFilters {
            has_publish: true,
            ..Default::default()
        };
        assert!(matches_filters(
            &ios,
            &publish,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        let ready = TargetFilters {
            readiness: ReadinessFilter::Ready,
            ..Default::default()
        };
        assert!(matches_filters(
            &linux,
            &ready,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        assert!(!matches_filters(
            &linux,
            &ready,
            &TargetReadiness::Unknown,
            false,
            "linux"
        ));
        let not_ready = TargetFilters {
            readiness: ReadinessFilter::NotReady,
            ..Default::default()
        };
        assert!(matches_filters(
            &linux,
            &not_ready,
            &TargetReadiness::NotReady(vec!["x".into()]),
            false,
            "linux"
        ));
        let experimental = TargetFilters {
            experimental_only: true,
            ..Default::default()
        };
        assert!(matches_filters(
            &plugin,
            &experimental,
            &TargetReadiness::Ready,
            true,
            "linux"
        ));
        assert!(!matches_filters(
            &linux,
            &experimental,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        let plugin_only = TargetFilters {
            plugin_only: true,
            ..Default::default()
        };
        assert!(matches_filters(
            &plugin,
            &plugin_only,
            &TargetReadiness::Ready,
            true,
            "linux"
        ));
        assert!(!matches_filters(
            &linux,
            &plugin_only,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        let search = TargetFilters {
            search: "APPIMAGE tauri".into(),
            tier: Some(1),
            ..Default::default()
        };
        assert!(matches_filters(
            &linux,
            &search,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
        let miss = TargetFilters {
            search: "nonexistent".into(),
            ..Default::default()
        };
        assert!(!matches_filters(
            &ios,
            &miss,
            &TargetReadiness::Ready,
            false,
            "linux"
        ));
    }

    #[test]
    fn choices_group_recommended_and_keep_unavailable_with_reasons() {
        let catalog = TargetsCatalog {
            count: 4,
            targets: vec![
                sample_target("linux", &["linux"], &[], &[]),
                sample_target("android", &["linux"], &[], &[]),
                sample_target("ios", &["macos"], &[], &[]),
                sample_target("web", &["linux", "macos"], &[], &[]),
            ],
            ..Default::default()
        };
        let doctor = doctor_with_ready(&[
            ("linux", true, &[], "builtin"),
            ("android", false, &["android-sdk"], "builtin"),
            ("ios", true, &[], "builtin"),
            ("web", true, &[], "builtin"),
        ]);
        let choices = target_choices(
            &[
                "linux".into(),
                "android".into(),
                "ios".into(),
                "custom".into(),
            ],
            Some(&catalog),
            Some(&doctor),
            &["custom".into()],
            "linux",
        );
        let find = |id: &str| choices.iter().find(|c| c.id == id).unwrap();
        assert!(find("linux").available && find("linux").recommended);
        assert!(!find("linux").plugin);
        assert_eq!(
            find("android").reason,
            Some(UnavailableReason::MissingProbes(vec!["android-sdk".into()]))
        );
        assert!(!find("android").recommended);
        assert_eq!(
            find("ios").reason,
            Some(UnavailableReason::Host(vec!["macos".into()]))
        );
        assert!(find("custom").plugin && find("custom").available);
        assert!(find("custom").supported_formats.is_empty());
        assert_eq!(
            default_selected(&choices, true),
            vec!["linux".to_string(), "custom".to_string()]
        );
        let catalog_choices = target_choices(&[], Some(&catalog), None, &[], "linux");
        assert_eq!(
            catalog_choices
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["linux", "android", "web"]
        );
        assert_eq!(
            default_selected(&catalog_choices, false),
            vec!["linux".to_string()]
        );
    }

    #[test]
    fn copy_json_and_plugin_config_ids_and_pending_selection() {
        let linux = sample_target("linux", &["linux"], &["v"], &[]);
        let json = copied_target_json(&linux, false);
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["id"], "linux");
        assert_eq!(value["builder"], "linux-appimage");
        assert!(value.get("event").is_none());
        let plugin = plugin_target_info("custom");
        let plugin_json: Value = serde_json::from_str(&copied_target_json(&plugin, true)).unwrap();
        assert_eq!(
            plugin_json,
            serde_json::json!({"id": "custom", "source": "plugin"})
        );
        let dir = std::env::temp_dir().join(format!("polypack-gtk-plugin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("polypack.toml");
        std::fs::write(
            &path,
            "[[plugins]]\nid = \"wasm-a\"\npath = \"a.wasm\"\n[[plugins]]\nid = \"wasm-b\"\n",
        )
        .unwrap();
        assert_eq!(plugin_ids_from_config(&path), vec!["wasm-a", "wasm-b"]);
        assert!(plugin_ids_from_config(&dir.join("missing.toml")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            apply_pending_selection(
                &["linux".into(), "web".into(), "android".into()],
                &["web".into(), "gone".into()]
            ),
            vec!["web".to_string()]
        );
        assert!(apply_pending_selection(&["linux".into()], &["web".into()]).is_empty());
    }

    #[test]
    fn host_compatible_checks_token() {
        let linux = sample_target("linux", &["linux"], &[], &[]);
        let both = sample_target("both", &["linux", "macos"], &[], &[]);
        let none = sample_target("none", &[], &[], &[]);
        assert!(host_compatible(&linux, "linux"));
        assert!(!host_compatible(&linux, "macos"));
        assert!(host_compatible(&both, "macos"));
        assert!(!host_compatible(&none, "linux"));
    }

    #[test]
    fn browser_targets_merges_catalog_plugins_and_readiness() {
        let catalog = TargetsCatalog::parse_stdout(SAMPLE).expect("可解析");
        let doctor = doctor_with_ready(&[
            ("custom", false, &["rust"], "plugin"),
            ("ghost", true, &[], "plugin"),
        ]);
        let rows = browser_targets(Some(&catalog), Some(&doctor), &["custom".into()]);
        let ids: Vec<&str> = rows.iter().map(|row| row.target.id.as_str()).collect();
        assert_eq!(ids, vec!["android", "linux", "custom", "ghost"]);
        let find = |id: &str| rows.iter().find(|row| row.target.id == id).unwrap();
        assert!(!find("linux").plugin);
        assert_eq!(find("linux").readiness, TargetReadiness::Ready);
        assert_eq!(
            find("android").readiness,
            TargetReadiness::NotReady(vec!["android-sdk".into()])
        );
        assert!(find("custom").plugin);
        assert_eq!(
            find("custom").readiness,
            TargetReadiness::NotReady(vec!["rust".into()])
        );
        assert_eq!(find("custom").target.format, "");
        assert!(find("custom").target.hosts.is_empty());
        assert!(find("ghost").plugin);
        assert_eq!(find("ghost").readiness, TargetReadiness::Ready);
        assert!(find("ghost").target.builder.is_none());
        let no_data = browser_targets(None, None, &["solo".into()]);
        assert_eq!(no_data.len(), 1);
        assert!(no_data[0].plugin);
        assert_eq!(no_data[0].readiness, TargetReadiness::Unknown);
        assert_eq!(no_data[0].target.id, "solo");
    }
}
