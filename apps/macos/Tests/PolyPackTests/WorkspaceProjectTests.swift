import XCTest
@testable import PolyPack

final class WorkspaceProjectTests: XCTestCase {
    private func makeTempDir(_ name: String = "proj") throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-ws-\(UUID().uuidString)", isDirectory: true)
            .appendingPathComponent(name, isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func write(_ text: String, to url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }

    // MARK: - MiniToml

    func testMiniTomlParsesSectionsScalarsArraysAndPlugins() {
        let text = """
        # top comment
        [package]
        name = "demo" # trailing comment
        version = '0.2.0'
        edition = 2021
        note = "line\\nnext"

        [ui]
        framework = "react"
        entry = "src/main.tsx"
        title = "a#b"

        [core]
        crate = "demo-core"

        [targets]
        web = {}
        linux = { format = "appimage" }

        [targets.android]
        format = "apk"

        [[plugins]]
        id = "acme.audit"

        [[plugins]]
        id = "acme.extra"

        [[plugins]]
        name = "no id here"
        """
        let toml = MiniToml.parse(text)
        XCTAssertTrue(toml.hasPackage)
        XCTAssertFalse(toml.hasWorkspace)
        XCTAssertEqual(toml.string("package", "name"), "demo")
        XCTAssertEqual(toml.string("package", "version"), "0.2.0")
        XCTAssertEqual(toml.string("package", "edition"), "")
        XCTAssertEqual(toml.string("package", "note"), "line\nnext")
        XCTAssertEqual(toml.string("ui", "framework"), "react")
        XCTAssertEqual(toml.string("ui", "entry"), "src/main.tsx")
        XCTAssertEqual(toml.string("ui", "title"), "a#b")
        XCTAssertEqual(toml.string("core", "crate"), "demo-core")
        XCTAssertEqual(toml.declaredTargets, ["web", "linux", "android"])
        XCTAssertEqual(toml.pluginIds, ["acme.audit", "acme.extra", ""])
        XCTAssertEqual(MiniToml.pluginIds(in: text), ["acme.audit", "acme.extra"])
        XCTAssertTrue(toml.sections.contains("targets.android"))
        XCTAssertTrue(toml.sections.contains("plugins"))
        XCTAssertFalse(toml.sections.contains("missing"))
    }

    func testMiniTomlWorkspaceMembersMultiline() {
        let text = """
        [workspace]
        members = [
          "apps/a",   # first
          'apps/b',
          "apps/c",
        ]
        """
        let toml = MiniToml.parse(text)
        XCTAssertTrue(toml.hasWorkspace)
        XCTAssertFalse(toml.hasPackage)
        XCTAssertEqual(toml.stringArrays["workspace.members"], ["apps/a", "apps/b", "apps/c"])
        XCTAssertFalse(toml.hasPackage)

        let summary = ProjectService.summarize(
            configURL: URL(fileURLWithPath: "/w/polypack.toml"),
            root: URL(fileURLWithPath: "/w"),
            toml: toml
        )
        XCTAssertTrue(summary.isWorkspace)
        XCTAssertEqual(summary.workspaceMembers, ["apps/a", "apps/b", "apps/c"])
        XCTAssertEqual(summary.declaredTargets, [])
        XCTAssertEqual(summary.packageName, "")

        let mixed = MiniToml.parse("[package]\nname = \"x\"\n[targets]\nweb = {}\n[workspace]\nmembers = [\"apps/a\"]\n")
        XCTAssertTrue(mixed.hasPackage)
        XCTAssertTrue(mixed.hasWorkspace)
        let mixedSummary = ProjectService.summarize(
            configURL: URL(fileURLWithPath: "/m/polypack.toml"),
            root: URL(fileURLWithPath: "/m"),
            toml: mixed
        )
        XCTAssertFalse(mixedSummary.isWorkspace)
        XCTAssertEqual(mixedSummary.packageName, "x")
        XCTAssertEqual(mixedSummary.declaredTargets, ["web"])
        XCTAssertEqual(mixedSummary.workspaceMembers, [])
    }

    func testMiniTomlLineHelpers() {
        XCTAssertEqual(MiniToml.stripComment("x = 1 # c").trimmingCharacters(in: .whitespaces), "x = 1")
        XCTAssertEqual(MiniToml.stripComment("a = \"x # y\" # z").trimmingCharacters(in: .whitespaces), "a = \"x # y\"")
        XCTAssertEqual(MiniToml.stripComment("no comment"), "no comment")

        let line = "a = \"b=c\""
        let eq = MiniToml.firstEqualsOutsideQuotes(line)
        XCTAssertNotNil(eq)
        if let eq = eq { XCTAssertEqual(String(line[..<eq]).trimmingCharacters(in: .whitespaces), "a") }
        XCTAssertNil(MiniToml.firstEqualsOutsideQuotes("no equals here"))
        XCTAssertNil(MiniToml.firstEqualsOutsideQuotes("\"a=b\" trailing"))
        XCTAssertNil(MiniToml.firstEqualsOutsideQuotes("'a=b'"))

        XCTAssertEqual(MiniToml.unquote("\"x\""), "x")
        XCTAssertEqual(MiniToml.unquote("'y'"), "y")
        XCTAssertNil(MiniToml.unquote("z"))
        XCTAssertNil(MiniToml.unquote("\"unterminated"))
        XCTAssertEqual(MiniToml.unquote("\"a\\tb\""), "a\tb")
        XCTAssertEqual(MiniToml.unescapeBasic("a\\nb\\tc\\rd\\\\e\\\"f\\q"), "a\nb\tc\rd\\e\"fq")

        XCTAssertTrue(MiniToml.arrayClosed("[\"a\"]"))
        XCTAssertFalse(MiniToml.arrayClosed("[\"a\","))
        XCTAssertTrue(MiniToml.arrayClosed("[ \"a]\", \"b\" ]"))

        XCTAssertEqual(MiniToml.parseStringArray("[\"a\", 'b', \"c\\\"d\", , \"e\"]"), ["a", "b", "c\"d", "e"])
        XCTAssertEqual(MiniToml.parseStringArray("not an array"), [])
        XCTAssertEqual(MiniToml.parseStringArray("[]"), [])
    }

    // MARK: - ProjectService

    func testOpenFolderAndSummary() throws {
        let dir = try makeTempDir()
        defer { try? FileManager.default.removeItem(at: dir.deletingLastPathComponent()) }
        let config = dir.appendingPathComponent("polypack.toml")
        try write("""
        [package]
        name = "demo"
        version = "0.2.0"

        [ui]
        framework = "vue"
        entry = "src/main.ts"

        [core]
        crate = "demo-core"

        [targets]
        web = {}
        android = {}

        [[plugins]]
        id = "acme.audit"
        [[plugins]]
        id = "acme.extra"
        """, to: config)

        let opened = try ProjectService.openFolder(dir)
        XCTAssertEqual(opened.configPath.lastPathComponent, "polypack.toml")
        XCTAssertEqual(opened.configPath, config.resolvingSymlinksInPath().standardizedFileURL)
        XCTAssertEqual(opened.root.lastPathComponent, dir.lastPathComponent)
        XCTAssertFalse(opened.summary.isWorkspace)
        XCTAssertEqual(opened.summary.packageName, "demo")
        XCTAssertEqual(opened.summary.packageVersion, "0.2.0")
        XCTAssertEqual(opened.summary.uiFramework, "vue")
        XCTAssertEqual(opened.summary.uiEntry, "src/main.ts")
        XCTAssertEqual(opened.summary.coreCrate, "demo-core")
        XCTAssertEqual(opened.summary.declaredTargets, ["web", "android"])
        XCTAssertEqual(opened.summary.workspaceMembers, [])
        XCTAssertEqual(opened.pluginIds, ["acme.audit", "acme.extra"])
        XCTAssertTrue(opened.configText.contains("name = \"demo\""))

        // Passing the config file path or the directory both resolve to the same project.
        let viaFile = try ProjectService.openFolder(config)
        XCTAssertEqual(viaFile, opened)
        let viaConfigDir = try ProjectService.openConfig(dir)
        XCTAssertEqual(viaConfigDir, opened)

        let custom = dir.appendingPathComponent("other-name.toml")
        try write("[package]\nname = \"custom\"\n", to: custom)
        let customOpened = try ProjectService.openConfig(custom)
        XCTAssertEqual(customOpened.configPath.lastPathComponent, "other-name.toml")
        XCTAssertEqual(customOpened.summary.packageName, "custom")
        XCTAssertEqual(customOpened.root.lastPathComponent, dir.lastPathComponent)
    }

    func testOpenErrors() throws {
        let dir = try makeTempDir("empty")
        defer { try? FileManager.default.removeItem(at: dir.deletingLastPathComponent()) }
        XCTAssertThrowsError(try ProjectService.openFolder(dir)) { error in
            let service = error as? ServiceError
            XCTAssertNotNil(service)
            XCTAssertTrue(service?.text(lang: "en").contains("polypack.toml") ?? false)
            XCTAssertTrue(service?.text(lang: "zh").contains("polypack.toml") ?? false)
        }
        XCTAssertThrowsError(try ProjectService.openConfig(dir.appendingPathComponent("nope.toml"))) { error in
            XCTAssertNotNil(error as? ServiceError)
        }
    }

    // MARK: - Workspace containment

    func testMemberRelative() throws {
        XCTAssertEqual(try Workspace.memberRelative("apps/demo"), "apps/demo")
        XCTAssertEqual(try Workspace.memberRelative("  ./apps//demo/  "), "apps/demo")
        XCTAssertEqual(try Workspace.memberRelative("a/../b"), "b")
        XCTAssertEqual(try Workspace.memberRelative("a/b/../c/./d"), "a/c/d")
        XCTAssertEqual(try Workspace.memberRelative("apps/demo/"), "apps/demo")

        for bad in ["/abs", " /abs", "\\abs", "C:foo", "c:/x", "../x", "a/../../x", ".", "", "   ", "///"] {
            XCTAssertThrowsError(try Workspace.memberRelative(bad), "expected rejection for \(bad)") { error in
                XCTAssertNotNil(error as? ServiceError)
            }
        }
    }

    func testResolveMemberContainment() throws {
        let base = FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-ws-\(UUID().uuidString)", isDirectory: true)
        let root = base.appendingPathComponent("root", isDirectory: true)
        let outside = base.appendingPathComponent("outside", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: base) }
        let fm = FileManager.default
        try fm.createDirectory(at: root.appendingPathComponent("apps/demo"), withIntermediateDirectories: true)
        try fm.createDirectory(at: outside, withIntermediateDirectories: true)
        try write("file", to: root.appendingPathComponent("apps/notdir"))
        try fm.createSymbolicLink(
            at: root.appendingPathComponent("apps/escape"),
            withDestinationURL: outside
        )
        try fm.createSymbolicLink(
            at: root.appendingPathComponent("apps/inlink"),
            withDestinationURL: root.appendingPathComponent("apps/demo")
        )

        let rootCanon = root.resolvingSymlinksInPath().standardizedFileURL
        let resolved = try Workspace.resolveMember(root: root, member: "apps/demo")
        XCTAssertEqual(resolved, rootCanon.appendingPathComponent("apps/demo"))

        let inlink = try Workspace.resolveMember(root: root, member: "./apps/inlink/")
        XCTAssertEqual(inlink, rootCanon.appendingPathComponent("apps/demo"))

        XCTAssertThrowsError(try Workspace.resolveMember(root: root, member: "apps/missing"))
        XCTAssertThrowsError(try Workspace.resolveMember(root: root, member: "apps/notdir")) { error in
            let service = error as? ServiceError
            XCTAssertTrue(service?.text(lang: "en").contains("not a directory") ?? false)
        }
        XCTAssertThrowsError(try Workspace.resolveMember(root: root, member: "apps/escape")) { error in
            let service = error as? ServiceError
            XCTAssertTrue(service?.text(lang: "en").contains("escapes") ?? false)
        }
        XCTAssertThrowsError(try Workspace.resolveMember(root: root, member: "../outside"))
        XCTAssertThrowsError(try Workspace.resolveMember(root: base.appendingPathComponent("nope"), member: "apps/demo"))

        XCTAssertEqual(Workspace.memberDirs(root: root, members: ["apps/demo", "apps/missing", "apps/escape"]), [resolved])
    }

    func testMemberChoicesAndConfigHelpers() throws {
        let base = FileManager.default.temporaryDirectory
            .appendingPathComponent("polypack-ws-\(UUID().uuidString)", isDirectory: true)
        let root = base.appendingPathComponent("root", isDirectory: true)
        let outside = base.appendingPathComponent("outside", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: base) }
        let fm = FileManager.default
        try fm.createDirectory(at: root.appendingPathComponent("apps/a"), withIntermediateDirectories: true)
        try fm.createDirectory(at: root.appendingPathComponent("apps/b"), withIntermediateDirectories: true)
        try fm.createDirectory(at: outside, withIntermediateDirectories: true)
        try write("""
        [package]
        name = "a"

        [targets]
        web = {}

        [[plugins]]
        id = "acme.p1"
        """, to: root.appendingPathComponent("apps/a/polypack.toml"))
        try write("file", to: root.appendingPathComponent("apps/notdir"))
        try fm.createSymbolicLink(at: root.appendingPathComponent("apps/escape"), withDestinationURL: outside)

        let choices = Workspace.memberChoices(
            root: root,
            members: ["apps/a", "apps/b", "apps/missing", "apps/notdir", "apps/escape"]
        )
        XCTAssertEqual(choices.map { $0.id }, ["a", "b"])
        let a = choices[0]
        XCTAssertEqual(a.raw, "apps/a")
        XCTAssertEqual(a.root.lastPathComponent, "a")
        XCTAssertEqual(a.configPath.lastPathComponent, "polypack.toml")
        XCTAssertTrue(a.hasConfig)
        XCTAssertEqual(a.declaredTargets, ["web"])
        XCTAssertEqual(a.pluginIds, ["acme.p1"])
        let b = choices[1]
        XCTAssertEqual(b.raw, "apps/b")
        XCTAssertFalse(b.hasConfig)
        XCTAssertEqual(b.declaredTargets, [])
        XCTAssertEqual(b.pluginIds, [])

        XCTAssertEqual(Workspace.memberConfigPath(root: root, raw: "apps/a")?.lastPathComponent, "polypack.toml")
        XCTAssertNil(Workspace.memberConfigPath(root: root, raw: "apps/b"))
        XCTAssertNil(Workspace.memberConfigPath(root: root, raw: "apps/escape"))
        XCTAssertEqual(Workspace.memberDeclaredTargets(root: root, raw: "apps/a"), ["web"])
        XCTAssertEqual(Workspace.memberDeclaredTargets(root: root, raw: "apps/b"), [])
        XCTAssertEqual(Workspace.memberPluginIds(root: root, raw: "apps/a"), ["acme.p1"])
        XCTAssertNil(Workspace.memberConfigText(root: root, raw: "apps/missing"))
    }

    func testWorkspaceMemberChoiceIsInside() {
        let root = URL(fileURLWithPath: "/a/b", isDirectory: true)
        XCTAssertTrue(WorkspaceMemberChoice.isInside(URL(fileURLWithPath: "/a/b", isDirectory: true), root: root))
        XCTAssertTrue(WorkspaceMemberChoice.isInside(URL(fileURLWithPath: "/a/b/c/d"), root: root))
        XCTAssertFalse(WorkspaceMemberChoice.isInside(URL(fileURLWithPath: "/a/bc"), root: root))
        XCTAssertFalse(WorkspaceMemberChoice.isInside(URL(fileURLWithPath: "/a"), root: root))
        XCTAssertFalse(WorkspaceMemberChoice.isInside(URL(fileURLWithPath: "/a/b/../c"), root: root))
    }
}
