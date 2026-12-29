import XCTest
@testable import PolyPack

final class I18nTests: XCTestCase {
    private struct Entry: Decodable {
        let zh: String
        let en: String
    }

    private struct Table: Decodable {
        let strings: [String: Entry]
    }

    private struct XCFile: Decodable {
        let strings: [String: XCString]
    }

    private struct XCString: Decodable {
        let localizations: [String: XCLoc]?
    }

    private struct XCLoc: Decodable {
        let stringUnit: XCUnit?
    }

    private struct XCUnit: Decodable {
        let value: String?
    }

    private static let overrideKeys: Set<String> = [
        "build.catalog_hint", "build.no_targets_available",
        "nav.section.workbench", "nav.section.build", "nav.section.signing",
        "nav.section.publish", "nav.section.extend", "nav.section.records", "nav.section.settings"
    ]

    /// `apps/macos/Tests/PolyPackTests/I18nTests.swift` → repository root.
    private func repoRoot() -> URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 {
            url = url.deletingLastPathComponent()
        }
        return url
    }

    private func loadSharedTable() throws -> [String: Entry] {
        let data = try XCTUnwrap(AppResources.data(named: "ui-strings", ext: "json"))
        return try JSONDecoder().decode(Table.self, from: data).strings
    }

    // MARK: - Resources

    func testSharedStringTableCompleteness() throws {
        let strings = try loadSharedTable()
        XCTAssertGreaterThan(strings.count, 250)
        XCTAssertEqual(Localizer.shared.tableCount, strings.count)
        for (key, entry) in strings {
            XCTAssertFalse(
                entry.zh.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                "empty zh for \(key)"
            )
            XCTAssertFalse(
                entry.en.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                "empty en for \(key)"
            )
        }
    }

    func testXCStringsMatchesSharedTable() throws {
        let shared = try loadSharedTable()
        let url = repoRoot().appendingPathComponent("apps/macos/Sources/PolyPack/Resources/Localizable.xcstrings")
        let xc = try JSONDecoder().decode(XCFile.self, from: Data(contentsOf: url)).strings
        XCTAssertEqual(Set(xc.keys), Set(shared.keys))
        for (key, entry) in shared {
            XCTAssertEqual(xc[key]?.localizations?["zh"]?.stringUnit?.value, entry.zh, "zh drift for \(key)")
            XCTAssertEqual(xc[key]?.localizations?["en"]?.stringUnit?.value, entry.en, "en drift for \(key)")
        }
    }

    // MARK: - Lookup & fallback

    func testLookupAndFallbacks() {
        let loc = Localizer.shared
        XCTAssertEqual(loc.text("signing.title", lang: "zh"), "签名与凭据")
        XCTAssertEqual(loc.text("signing.title", lang: "en"), "Signing & Credentials")
        XCTAssertEqual(loc.text("help.title", lang: "zh"), "帮助")
        XCTAssertEqual(loc.text("help.title", lang: "en"), "Help")
        XCTAssertEqual(loc.text("common.close", lang: "zh"), "关闭")
        XCTAssertEqual(loc.text("common.close", lang: "en"), "Close")
        XCTAssertEqual(loc.text("state.succeeded", lang: "zh"), "成功")
        XCTAssertEqual(loc.text("state.succeeded", lang: "en"), "Succeeded")
        // Non-"zh" languages fall back to the English column.
        XCTAssertEqual(loc.text("signing.title", lang: "fr"), "Signing & Credentials")

        // Existing keys ignore inline fallbacks.
        XCTAssertEqual(loc.text("signing.title", lang: "zh", zh: "FALLBACK", en: "FALLBACK"), "签名与凭据")

        // Missing keys use inline fallbacks, then the key itself.
        XCTAssertEqual(loc.text("no.such.key", lang: "zh", zh: "中文"), "中文")
        XCTAssertEqual(loc.text("no.such.key", lang: "en", zh: "中文"), "中文")
        XCTAssertEqual(loc.text("no.such.key", lang: "zh", en: "English"), "English")
        XCTAssertEqual(loc.text("no.such.key", lang: "en", en: "English"), "English")
        XCTAssertEqual(loc.text("no.such.key", lang: "zh", zh: "", en: "English"), "English")
        XCTAssertEqual(loc.text("no.such.key", lang: "en", zh: "中文", en: ""), "中文")
        XCTAssertEqual(loc.text("no.such.key", lang: "zh"), "no.such.key")
        XCTAssertEqual(loc.text("no.such.key", lang: "en"), "no.such.key")

        XCTAssertEqual(Localizer.fill("已选择 {count} 个目标", count: 3), "已选择 3 个目标")
        XCTAssertEqual(Localizer.fill("Selected {count} items", count: 0), "Selected 0 items")
        XCTAssertEqual(Localizer.fill("no placeholder", count: 9), "no placeholder")
    }

    func testMacOSOverrides() {
        let loc = Localizer.shared
        XCTAssertEqual(loc.text("nav.section.workbench", lang: "zh"), "工作台")
        XCTAssertEqual(loc.text("nav.section.workbench", lang: "en"), "Workbench")
        XCTAssertEqual(loc.text("nav.section.build", lang: "zh"), "构建")
        XCTAssertEqual(loc.text("nav.section.build", lang: "en"), "Build")
        XCTAssertEqual(loc.text("nav.section.signing", lang: "zh"), "签名")
        XCTAssertEqual(loc.text("nav.section.signing", lang: "en"), "Signing")
        XCTAssertEqual(loc.text("nav.section.publish", lang: "zh"), "发布")
        XCTAssertEqual(loc.text("nav.section.publish", lang: "en"), "Publish")
        XCTAssertEqual(loc.text("nav.section.extend", lang: "zh"), "扩展")
        XCTAssertEqual(loc.text("nav.section.extend", lang: "en"), "Extend")
        XCTAssertEqual(loc.text("nav.section.records", lang: "zh"), "记录")
        XCTAssertEqual(loc.text("nav.section.records", lang: "en"), "Records")
        XCTAssertEqual(loc.text("nav.section.settings", lang: "zh"), "设置")
        XCTAssertEqual(loc.text("nav.section.settings", lang: "en"), "Settings")

        // Shared wording mentions Linux; macOS overrides must replace it.
        for key in ["build.catalog_hint", "build.no_targets_available"] {
            let zh = loc.text(key, lang: "zh")
            let en = loc.text(key, lang: "en")
            XCTAssertTrue(zh.contains("macOS"), "zh \(key) should mention macOS")
            XCTAssertTrue(en.contains("macOS"), "en \(key) should mention macOS")
            XCTAssertFalse(zh.contains("Linux"), "zh \(key) should not mention Linux")
            XCTAssertFalse(en.contains("Linux"), "en \(key) should not mention Linux")
        }
    }

    func testPageAndSectionTitles() {
        let loc = Localizer.shared
        for page in AppPage.allCases {
            for lang in ["zh", "en"] {
                let title = loc.text(page.titleKey, lang: lang)
                XCTAssertNotEqual(title, page.titleKey, "untranslated \(lang) title for page \(page.rawValue)")
                XCTAssertFalse(title.isEmpty)
            }
        }
        for section in NavSection.allCases {
            for lang in ["zh", "en"] {
                let title = loc.text(section.titleKey, lang: lang)
                XCTAssertNotEqual(title, section.titleKey, "untranslated \(lang) title for section \(section.rawValue)")
                XCTAssertFalse(title.isEmpty)
            }
        }
        for key in [
            "state.queued", "state.running", "state.succeeded", "state.warning",
            "state.failed", "state.cancelled", "state.skipped",
            "build.stage_plan", "build.stage_probe", "build.stage_compile",
            "build.stage_bundle", "build.stage_package", "build.stage_sign",
            "build.stage_verify", "build.stage_budget"
        ] {
            XCTAssertNotEqual(loc.text(key, lang: "zh"), key, "untranslated zh key \(key)")
            XCTAssertNotEqual(loc.text(key, lang: "en"), key, "untranslated en key \(key)")
        }
    }

    // MARK: - Static key coverage

    func testSingleArgTranslationKeysAreCovered() throws {
        let sources = repoRoot().appendingPathComponent("apps/macos/Sources/PolyPack")
        let fm = FileManager.default
        guard let enumerator = fm.enumerator(at: sources, includingPropertiesForKeys: nil) else {
            return XCTFail("cannot enumerate \(sources.path)")
        }
        let regex = try NSRegularExpression(pattern: #"\.t\("([^"]+)"\)"#)
        var keys = Set<String>()
        for case let url as URL in enumerator where url.pathExtension == "swift" {
            guard let text = try? String(contentsOf: url, encoding: .utf8) else { continue }
            let ns = text as NSString
            for match in regex.matches(in: text, range: NSRange(location: 0, length: ns.length)) {
                if match.numberOfRanges > 1 {
                    keys.insert(ns.substring(with: match.range(at: 1)))
                }
            }
        }
        XCTAssertGreaterThan(keys.count, 100, "single-arg t() scan found too few keys")
        let shared = try loadSharedTable()
        let missing = keys
            .filter { shared[$0] == nil && !Self.overrideKeys.contains($0) }
            .sorted()
        XCTAssertTrue(missing.isEmpty, "untranslated keys: \(missing.joined(separator: ", "))")
    }
}
