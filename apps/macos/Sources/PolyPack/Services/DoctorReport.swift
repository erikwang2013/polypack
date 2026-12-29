import Foundation

struct ProbeFound: Equatable {
    let id: String
    let path: String
    let version: String
}

struct ProbeItem: Equatable {
    let id: String
    let found: ProbeFound?
    let requiredFor: [String]
    let note: String?
}

struct TargetGap: Equatable {
    let id: String
    let missing: [String]
    let ready: Bool
    let source: String?
}

struct DoctorSummary: Equatable {
    var found: Int = 0
    var missing: Int = 0
    var probes: Int = 0
    var targetsReady: Int = 0
}

struct DoctorHost: Equatable {
    let triple: String
    let os: String
    let arch: String
}

/// Parsed `polypack doctor --json` stream: summary line (`event:"doctor"`) and
/// probe rows (`event:"probe"`, also accepting legacy rows without `event`).
struct DoctorReport: Equatable {
    var summary = DoctorSummary()
    var probes: [ProbeItem] = []
    var targets: [TargetGap] = []
    var host: DoctorHost?

    var missingCount: Int {
        probes.filter { $0.found == nil }.count
    }

    static func fromEvents(_ events: [JSONValue]) -> DoctorReport? {
        var report = DoctorReport()
        var sawDoctor = false
        for event in events {
            guard let object = event.objectValue else { continue }
            let name = event["event"]?.stringValue
            if name == "doctor" {
                report.summary = parseSummary(event["summary"])
                report.targets = parseGaps(event["targets"])
                if let host = event["host"]?.objectValue {
                    report.host = DoctorHost(
                        triple: host["triple"]?.stringValue ?? "",
                        os: host["os"]?.stringValue ?? "",
                        arch: host["arch"]?.stringValue ?? ""
                    )
                }
                sawDoctor = true
                continue
            }
            if name == nil || name == "probe" {
                if let rawId = object["id"]?.stringValue, let probe = parseProbe(object, rawId: rawId) {
                    report.probes.append(probe)
                }
            }
        }
        return (sawDoctor || !report.probes.isEmpty) ? report : nil
    }

    static func parseStdout(_ stdout: String) -> DoctorReport? {
        let events = stdout.split(whereSeparator: \.isNewline).compactMap { JSONValue(string: String($0)) }
        return fromEvents(events)
    }

    private static func parseSummary(_ value: JSONValue?) -> DoctorSummary {
        guard let value = value, value.objectValue != nil else { return DoctorSummary() }
        return DoctorSummary(
            found: value.int("found", default: 0),
            missing: value.int("missing", default: 0),
            probes: value.int("probes", default: 0),
            targetsReady: value.int("targets_ready", default: 0)
        )
    }

    private static func parseGaps(_ value: JSONValue?) -> [TargetGap] {
        guard let items = value?.arrayValue else { return [] }
        return items.compactMap { item in
            guard let id = item.nonEmpty("id") else { return nil }
            return TargetGap(
                id: id,
                missing: item.strings("missing"),
                ready: item.bool("ready", default: false),
                source: item.nonEmpty("source")
            )
        }
    }

    private static func parseProbe(_ object: [String: JSONValue], rawId: String) -> ProbeItem? {
        var found: ProbeFound?
        if let foundValue = object["found"], !foundValue.isNull {
            guard let foundObject = foundValue.objectValue else { return nil }
            found = ProbeFound(
                id: foundObject["id"]?.stringValue ?? "",
                path: foundObject["path"]?.stringValue ?? "",
                version: foundObject["version"]?.stringValue ?? ""
            )
        }
        let note = object["note"]?.stringValue
        let requiredFor = object["required_for"]?.stringArray ?? []
        return ProbeItem(id: rawId, found: found, requiredFor: requiredFor, note: note)
    }

    static func args(config: String?) -> [String] {
        var args = ["doctor"]
        if let config = config {
            args.append("--config")
            args.append(config)
        }
        return args
    }
}
