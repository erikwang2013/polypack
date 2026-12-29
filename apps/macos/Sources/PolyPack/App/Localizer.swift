import Foundation

enum AppInfo {
    static let name = "PolyPack"
    static let bundleID = "com.polypack.app"
    static let version = "0.1.0"
    static let minMacOS = "13.0"
}

/// Bilingual string table loaded from the shared `ui-strings.json` resource.
/// Views call `app.t(...)`; because `AppModel` republishes on settings changes,
/// switching `settings.lang` retranslates the whole UI.
final class Localizer {
    static let shared = Localizer()

    private struct Entry: Decodable {
        let zh: String
        let en: String
    }

    private struct Table: Decodable {
        let strings: [String: Entry]
    }

    private let table: [String: Entry]
    /// Host-specific wording for shared keys that mention Linux, plus macOS-only
    /// section headings (resolved through the same lookup).
    private let overrides: [String: Entry]

    init() {
        var loaded: [String: Entry] = [:]
        if let data = AppResources.data(named: "ui-strings", ext: "json"),
           let decoded = try? JSONDecoder().decode(Table.self, from: data) {
            loaded = decoded.strings
        }
        table = loaded
        overrides = [
            "build.catalog_hint": Entry(
                zh: "未声明目标，使用 polypack targets（tier 1，支持 macOS 宿主），默认只选中第一个。",
                en: "No declared targets; using polypack targets (tier 1, macOS hosts), only the first is preselected."
            ),
            "build.no_targets_available": Entry(
                zh: "没有可在 macOS 上构建的 tier 1 目标。",
                en: "No tier 1 targets buildable on macOS."
            ),
            "nav.section.workbench": Entry(zh: "工作台", en: "Workbench"),
            "nav.section.build": Entry(zh: "构建", en: "Build"),
            "nav.section.signing": Entry(zh: "签名", en: "Signing"),
            "nav.section.publish": Entry(zh: "发布", en: "Publish"),
            "nav.section.extend": Entry(zh: "扩展", en: "Extend"),
            "nav.section.records": Entry(zh: "记录", en: "Records"),
            "nav.section.settings": Entry(zh: "设置", en: "Settings")
        ]
    }

    func text(_ key: String, lang: String, zh: String = "", en: String = "") -> String {
        let isZh = lang == "zh"
        if let entry = overrides[key] ?? table[key] {
            return isZh ? entry.zh : entry.en
        }
        if isZh {
            return zh.isEmpty ? (en.isEmpty ? key : en) : zh
        }
        return en.isEmpty ? (zh.isEmpty ? key : zh) : en
    }

    static func fill(_ template: String, count: Int) -> String {
        template.replacingOccurrences(of: "{count}", with: String(count))
    }

    var tableCount: Int { table.count }
}
