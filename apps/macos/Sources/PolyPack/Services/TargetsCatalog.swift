import Foundation

struct TargetInfo: Equatable {
    var id: String = ""
    var tier: Int = 0
    var format: String = ""
    var runtime: String = ""
    var hosts: [String] = []
    var verify: [String] = []
    var publish: [String] = []
    var requiredProbes: [String] = []
    var bridge: String?
    var builder: String?
    var experimental: Bool = false
    var ui: [String] = []

    static func parse(_ event: JSONValue) -> TargetInfo? {
        guard let id = event.nonEmpty("id") else { return nil }
        return TargetInfo(
            id: id,
            tier: event.int("tier", default: 0),
            format: event.str("format", default: ""),
            runtime: event.str("runtime", default: ""),
            hosts: event.strings("hosts"),
            verify: event.strings("verify"),
            publish: event.strings("publish"),
            requiredProbes: event.strings("required_probes"),
            bridge: event.nonEmpty("bridge"),
            builder: event.nonEmpty("builder"),
            experimental: event.bool("experimental", default: false),
            ui: event.strings("ui")
        )
    }

    /// Full catalog fields as pretty JSON (mirrors `TargetInfo` serialization).
    var jsonValue: JSONValue {
        .object([
            "id": .string(id),
            "tier": .number(Double(tier)),
            "format": .string(format),
            "runtime": .string(runtime),
            "hosts": .array(hosts.map { .string($0) }),
            "verify": .array(verify.map { .string($0) }),
            "publish": .array(publish.map { .string($0) }),
            "required_probes": .array(requiredProbes.map { .string($0) }),
            "bridge": bridge.map { .string($0) } ?? .null,
            "builder": builder.map { .string($0) } ?? .null,
            "experimental": .bool(experimental),
            "ui": .array(ui.map { .string($0) })
        ])
    }

    /// Supported formats for this target (dropdown / summary).
    var supportedFormats: [String] {
        var formats: [String]
        switch id {
        case "windows": formats = ["msi", "nsis"]
        case "linux": formats = ["appimage", "deb", "rpm", "flatpak", "snap"]
        case "ubuntu": formats = ["deb", "flatpak", "snap"]
        case "fedora": formats = ["rpm", "flatpak"]
        case "mint": formats = ["deb", "flatpak"]
        case "vxworks": formats = ["library", "image"]
        case "qnx": formats = ["image", "library"]
        default: formats = []
        }
        if !format.isEmpty && !formats.contains(format) {
            formats.append(format)
        }
        return formats.filter { !$0.isEmpty }
    }
}

struct TargetsCatalog: Equatable {
    var count: Int = 0
    var headless: Bool = false
    var tier: Int?
    var targets: [TargetInfo] = []

    static func fromEvents(_ events: [JSONValue]) -> TargetsCatalog? {
        var catalog = TargetsCatalog()
        var sawHeader = false
        for event in events {
            guard let name = event.nonEmpty("event") else { continue }
            switch name {
            case "targets":
                catalog.count = Int(event.uint64("count", default: 0))
                catalog.headless = event.bool("headless", default: false)
                catalog.tier = event["tier"]?.intValue
                sawHeader = true
            case "target":
                if let info = TargetInfo.parse(event) {
                    catalog.targets.append(info)
                }
            default:
                break
            }
        }
        if sawHeader || !catalog.targets.isEmpty {
            if !sawHeader { catalog.count = catalog.targets.count }
            return catalog
        }
        return nil
    }

    static func parseStdout(_ stdout: String) -> TargetsCatalog? {
        let events = stdout.split(whereSeparator: \.isNewline).compactMap { JSONValue(string: String($0)) }
        return fromEvents(events)
    }

    static func args(tier: Int? = nil, headless: Bool = false) -> [String] {
        var args = ["targets"]
        if let tier = tier {
            args.append("--tier")
            args.append(String(tier))
        }
        if headless { args.append("--headless") }
        return args
    }
}

/// Why a target cannot be built on this host (UI localizes the text).
enum UnavailableReason: Equatable {
    case host([String])
    case missingProbes([String])
}

struct TargetChoice: Equatable {
    let id: String
    let format: String
    let supportedFormats: [String]
    let hosts: [String]
    let available: Bool
    let reason: UnavailableReason?
    let recommended: Bool
    let plugin: Bool
}

enum TargetReadiness: Equatable {
    case ready
    case notReady([String])
    case unknown

    var missing: [String] {
        if case .notReady(let missing) = self { return missing }
        return []
    }
}

enum ReadinessFilter: Equatable {
    case any, ready, notReady
}

struct TargetFilters: Equatable {
    var search: String = ""
    var tier: Int?
    var hostCompatibleOnly = false
    var readiness: ReadinessFilter = .any
    var hasVerify = false
    var hasPublish = false
    var experimentalOnly = false
    var pluginOnly = false
}

struct BrowserTarget: Equatable {
    let target: TargetInfo
    let plugin: Bool
    let readiness: TargetReadiness
}

enum TargetQueries {
    static func hostCompatible(_ target: TargetInfo, token: String) -> Bool {
        target.hosts.contains(token)
    }

    /// Missing probes for a target: doctor gap first, then probe `required_for` reverse lookup.
    static func targetMissingProbes(id: String, doctor: DoctorReport) -> [String]? {
        if let gap = doctor.targets.first(where: { $0.id == id }) {
            return gap.missing
        }
        var matched = false
        var missing: [String] = []
        for probe in doctor.probes where probe.requiredFor.contains(id) {
            matched = true
            if probe.found == nil { missing.append(probe.id) }
        }
        return matched ? missing : nil
    }

    static func targetReadiness(_ target: TargetInfo, doctor: DoctorReport?) -> TargetReadiness {
        guard let doctor = doctor else { return .unknown }
        if let gap = doctor.targets.first(where: { $0.id == target.id }) {
            if !gap.missing.isEmpty { return .notReady(gap.missing) }
            if gap.ready { return .ready }
            return target.requiredProbes.isEmpty ? .notReady([]) : .unknown
        }
        var matched = false
        var missing: [String] = []
        for probe in doctor.probes {
            let linked = probe.requiredFor.contains(target.id) || target.requiredProbes.contains(probe.id)
            if linked {
                matched = true
                if probe.found == nil { missing.append(probe.id) }
            }
        }
        if matched {
            return missing.isEmpty ? .ready : .notReady(missing)
        }
        return .unknown
    }

    static func matchesFilters(
        _ target: TargetInfo,
        filters: TargetFilters,
        readiness: TargetReadiness,
        isPlugin: Bool,
        hostToken: String
    ) -> Bool {
        if let tier = filters.tier, target.tier != tier { return false }
        if filters.hostCompatibleOnly && !hostCompatible(target, token: hostToken) { return false }
        if filters.hasVerify && target.verify.isEmpty { return false }
        if filters.hasPublish && target.publish.isEmpty { return false }
        if filters.experimentalOnly && !target.experimental { return false }
        if filters.pluginOnly && !isPlugin { return false }
        switch filters.readiness {
        case .any: break
        case .ready: if readiness != .ready { return false }
        case .notReady:
            if case .notReady = readiness {} else { return false }
        }
        let query = filters.search.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if !query.isEmpty {
            var parts = [target.id, target.format, target.runtime, target.builder ?? "", target.bridge ?? ""]
            parts.append(contentsOf: target.hosts)
            parts.append(contentsOf: target.verify)
            parts.append(contentsOf: target.publish)
            parts.append(contentsOf: target.requiredProbes)
            let haystack = parts.joined(separator: " ").lowercased()
            let terms = query.split(whereSeparator: \.isWhitespace).map(String.init)
            if !terms.allSatisfy({ haystack.contains($0) }) { return false }
        }
        return true
    }

    /// Copy-JSON text: plugin targets expose only known fields; builtins full fields.
    static func copiedTargetJson(_ target: TargetInfo, isPlugin: Bool) -> String {
        if isPlugin {
            return JSONValue.object([
                "id": .string(target.id),
                "source": .string("plugin")
            ]).encoded(pretty: true)
        }
        return target.jsonValue.encoded(pretty: true)
    }

    static func pluginTargetInfo(_ id: String) -> TargetInfo {
        TargetInfo(id: id)
    }

    /// Build page candidates: declared targets (or host-compatible tier≤1 from the
    /// catalog) + config plugin ids, with availability / disable reason / recommended.
    static func targetChoices(
        declared: [String],
        catalog: TargetsCatalog?,
        doctor: DoctorReport?,
        pluginIds: [String],
        hostOS: String
    ) -> [TargetChoice] {
        let token = Platform.catalogHostToken(hostOS)
        var ids: [String] = []
        if !declared.isEmpty {
            ids.append(contentsOf: declared)
        } else if let catalog = catalog {
            for target in catalog.targets where target.tier <= 1 && hostCompatible(target, token: token) {
                ids.append(target.id)
            }
        }
        for id in pluginIds where !ids.contains(id) {
            ids.append(id)
        }
        return ids.map { id in
            let builtin = catalog?.targets.first { $0.id == id }
            let gapSource = doctor?.targets.first { $0.id == id }?.source
            let plugin = pluginIds.contains(id) || gapSource == "plugin"
            let format = builtin?.format ?? ""
            let supportedFormats = builtin?.supportedFormats ?? []
            let hosts = builtin?.hosts ?? []
            let missing = doctor.flatMap { targetMissingProbes(id: id, doctor: $0) } ?? []
            let reason: UnavailableReason?
            if !hosts.isEmpty && !hosts.contains(token) {
                reason = .host(hosts)
            } else if !missing.isEmpty {
                reason = .missingProbes(missing)
            } else {
                reason = nil
            }
            let available = reason == nil
            return TargetChoice(
                id: id,
                format: format,
                supportedFormats: supportedFormats,
                hosts: hosts,
                available: available,
                reason: reason,
                recommended: available,
                plugin: plugin
            )
        }
    }

    /// Default checked ids: declared mode → all available; catalog mode → first available.
    static func defaultSelected(choices: [TargetChoice], fromDeclared: Bool) -> [String] {
        var available = choices.filter { $0.available }
        if fromDeclared {
            return available.map { $0.id }
        }
        if available.isEmpty { available = choices }
        return available.first.map { [$0.id] } ?? []
    }

    /// Keep only pending ids that exist in candidates, preserving candidate order.
    static func applyPendingSelection(ids: [String], pending: [String]) -> [String] {
        ids.filter { pending.contains($0) }
    }

    static func targetDefaultFormat(id: String, catalog: TargetsCatalog?) -> String {
        catalog?.targets.first { $0.id == id }?.format ?? ""
    }

    /// Target browser rows: catalog targets + config/doctor plugin target ids.
    static func browserTargets(
        catalog: TargetsCatalog?,
        doctor: DoctorReport?,
        configPluginIds: [String]
    ) -> [BrowserTarget] {
        var pluginIds = configPluginIds
        if let doctor = doctor {
            for gap in doctor.targets where gap.source == "plugin" && !pluginIds.contains(gap.id) {
                pluginIds.append(gap.id)
            }
        }
        var out: [BrowserTarget] = []
        if let catalog = catalog {
            for target in catalog.targets {
                out.append(BrowserTarget(
                    target: target,
                    plugin: pluginIds.contains(target.id),
                    readiness: targetReadiness(target, doctor: doctor)
                ))
            }
        }
        for id in pluginIds where !out.contains(where: { $0.target.id == id }) {
            let target = pluginTargetInfo(id)
            out.append(BrowserTarget(target: target, plugin: true, readiness: targetReadiness(target, doctor: doctor)))
        }
        return out
    }
}
