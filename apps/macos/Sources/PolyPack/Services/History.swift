import Foundation

/// Build history: JSONL reader/redaction, workspace aggregation, filtering,
/// timestamp formatting and artifact path resolution.
/// Mirrors `apps/linux/src/history.rs`.

struct HistoryRecord: Equatable {
    var schemaVersion: UInt32
    var buildId: String
    var ts: UInt64
    var target: String
    var event: String
    var status: String
    var durationMs: UInt64
    var artifact: String?
    var artifactDigest: String?
    var errorCode: String?

    init?(json: JSONValue) {
        guard let schema = json["schema_version"]?.intValue,
              let buildId = json["build_id"]?.stringValue,
              let ts = json["ts"]?.uint64Value,
              let target = json["target"]?.stringValue,
              let event = json["event"]?.stringValue,
              let status = json["status"]?.stringValue,
              let duration = json["duration_ms"]?.uint64Value
        else { return nil }
        self.schemaVersion = UInt32(clamping: schema)
        self.buildId = buildId
        self.ts = ts
        self.target = target
        self.event = event
        self.status = status
        self.durationMs = duration
        self.artifact = json["artifact"]?.stringValue
        self.artifactDigest = json["artifact_digest"]?.stringValue
        self.errorCode = json["error_code"]?.stringValue
    }
}

struct HistoryRead: Equatable {
    var records: [HistoryRecord] = []
    var skipped: Int = 0
}

struct WorkspaceMember: Equatable {
    let id: String
    let root: URL
}

struct MemberRecord: Equatable {
    let member: String?
    let root: URL
    let record: HistoryRecord
}

struct TargetGroup: Equatable {
    let target: String
    let latestStatus: String
    let latestTs: UInt64
    let latestDurationMs: UInt64
    let artifact: String?
    let artifactDigest: String?
    let errorCode: String?
    let latestMember: String?
    let latestRoot: URL
    let successCount: Int
    let warningCount: Int
    let failureCount: Int
    let recent: [MemberRecord]
}

struct ScopedHistory: Equatable {
    var records: [MemberRecord] = []
    var skipped: Int = 0
    var workspace: Bool = false
    var members: [WorkspaceMember] = []
    var error: String?
}

enum HistoryService {
    static let redactedPath = "<redacted>"

    // MARK: - Paths & reading

    static func historyPath(_ root: URL) -> URL {
        root.appendingPathComponent(".polypack", isDirectory: true)
            .appendingPathComponent("history", isDirectory: true)
            .appendingPathComponent("events.jsonl")
    }

    static func loadHistoryFile(root: URL) throws -> HistoryRead {
        let path = historyPath(root)
        let data: Data
        do {
            data = try Data(contentsOf: path)
        } catch {
            let nsError = error as NSError
            if nsError.domain == NSCocoaErrorDomain && nsError.code == NSFileReadNoSuchFileError {
                return HistoryRead()
            }
            throw ServiceError(
                zh: "\(path.path): \(error.localizedDescription)",
                en: "\(path.path): \(error.localizedDescription)"
            )
        }
        let text = String(decoding: data, as: UTF8.self)
        var out = HistoryRead()
        for line in text.split(whereSeparator: \.isNewline) {
            let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty { continue }
            guard let value = JSONValue(string: trimmed), var record = HistoryRecord(json: value) else {
                out.skipped += 1
                continue
            }
            if let artifact = record.artifact {
                record.artifact = redactArtifact(root: root, artifact: artifact)
            }
            out.records.append(record)
        }
        return out
    }

    static func readHistory(root: URL) -> HistoryRead {
        (try? loadHistoryFile(root: root)) ?? HistoryRead()
    }

    // MARK: - Artifact paths

    private static func canonicalExisting(_ url: URL) -> URL? {
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return url.resolvingSymlinksInPath().standardizedFileURL
    }

    private static func canonicalOrRoot(_ root: URL) -> URL {
        canonicalExisting(root) ?? root.standardizedFileURL
    }

    /// In-project absolute paths become relative; outside paths and `..` traversals `<redacted>`.
    static func redactArtifact(root: URL, artifact: String) -> String {
        if artifact.hasPrefix("/") {
            let rootCanon = canonicalOrRoot(root)
            let rawURL = URL(fileURLWithPath: artifact)
            let candidate: URL
            if let canon = canonicalExisting(rawURL) {
                candidate = canon
            } else if rawURL.pathComponents.contains("..") {
                return redactedPath
            } else {
                candidate = rawURL
            }
            let candidateParts = candidate.standardizedFileURL.pathComponents
            let rootParts = rootCanon.standardizedFileURL.pathComponents
            guard candidateParts.count >= rootParts.count,
                  Array(candidateParts.prefix(rootParts.count)) == rootParts else {
                return redactedPath
            }
            let relative = Array(candidateParts.dropFirst(rootParts.count))
            if relative.isEmpty { return "." }
            if relative.contains("..") { return redactedPath }
            return relative.joined(separator: "/").replacingOccurrences(of: "\\", with: "/")
        }
        let normalized = artifact.replacingOccurrences(of: "\\", with: "/")
        if normalized.split(separator: "/", omittingEmptySubsequences: false).contains("..") {
            return redactedPath
        }
        return normalized
    }

    /// Resolve a record artifact inside the project root; nil for redacted,
    /// escaping, traversal or symlink-escape paths. Does not require existence.
    static func resolveArtifact(root: URL, artifact: String) -> URL? {
        let trimmed = artifact.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty || trimmed == redactedPath { return nil }
        let relative = redactArtifact(root: root, artifact: trimmed)
        if relative.isEmpty || relative == redactedPath || relative == "." { return nil }
        if relative.hasPrefix("/") { return nil }
        let parts = relative.split(separator: "/", omittingEmptySubsequences: true).map(String.init)
        if parts.isEmpty || parts.contains("..") { return nil }
        guard let rootCanon = canonicalExisting(root) else { return nil }
        let fm = FileManager.default
        let joined = root.appendingPathComponent(relative)
        if fm.fileExists(atPath: joined.path) {
            guard let target = canonicalExisting(joined) else { return nil }
            return Workspace.isInside(target, root: rootCanon) ? joined : nil
        }
        var ancestor = joined
        while true {
            if fm.fileExists(atPath: ancestor.path) {
                guard let canon = canonicalExisting(ancestor) else { return nil }
                return Workspace.isInside(canon, root: rootCanon) ? joined : nil
            }
            if ancestor.path == root.standardizedFileURL.path || ancestor.path == "/" { break }
            let parent = ancestor.deletingLastPathComponent()
            if parent.path == ancestor.path { break }
            ancestor = parent
        }
        return joined
    }

    // MARK: - Workspace scoping

    static func workspaceMemberId(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let stripped = trimmed.trimmingCharacters(in: CharacterSet(charactersIn: "/\\"))
        if let last = stripped.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last {
            return String(last)
        }
        return raw
    }

    static func detectWorkspace(root: URL) -> [WorkspaceMember] {
        detectWorkspaceChecked(root: root).members
    }

    private static func detectWorkspaceChecked(root: URL) -> (workspace: Bool, members: [WorkspaceMember], errors: [String]) {
        guard let project = try? ProjectService.openFolder(root), project.summary.isWorkspace else {
            return (false, [], [])
        }
        var members: [WorkspaceMember] = []
        var errors: [String] = []
        for raw in project.summary.workspaceMembers {
            do {
                let dir = try Workspace.resolveMember(root: root, member: raw)
                members.append(WorkspaceMember(id: workspaceMemberId(raw), root: dir))
            } catch let error as ServiceError {
                errors.append(error.en)
            } catch {
                errors.append(error.localizedDescription)
            }
        }
        return (true, members, errors)
    }

    static func loadMemberRecords(roots: [(member: String?, root: URL)]) -> (records: [MemberRecord], skipped: Int, error: String?) {
        var records: [MemberRecord] = []
        var skipped = 0
        var errors: [String] = []
        for entry in roots {
            do {
                let read = try loadHistoryFile(root: entry.root)
                skipped += read.skipped
                records.append(contentsOf: read.records.map {
                    MemberRecord(member: entry.member, root: entry.root, record: $0)
                })
            } catch let error as ServiceError {
                errors.append(error.en)
            } catch {
                errors.append(error.localizedDescription)
            }
        }
        return (records, skipped, errors.isEmpty ? nil : errors.joined(separator: "; "))
    }

    static func loadHistoryScoped(root: URL) -> ScopedHistory {
        let checked = detectWorkspaceChecked(root: root)
        var roots: [(member: String?, root: URL)] = [(nil, root)]
        roots.append(contentsOf: checked.members.map { (Optional($0.id), $0.root) })
        let (records, skipped, readError) = loadMemberRecords(roots: roots)
        var errors = checked.errors
        if let readError = readError { errors.append(readError) }
        return ScopedHistory(
            records: records,
            skipped: skipped,
            workspace: checked.workspace,
            members: checked.members,
            error: errors.isEmpty ? nil : errors.joined(separator: "; ")
        )
    }

    // MARK: - Aggregation

    static func aggregateScoped(
        records: [MemberRecord],
        limit: Int,
        targetFilter: String?,
        memberFilter: String?
    ) -> [TargetGroup] {
        var buckets: [String: [MemberRecord]] = [:]
        for item in records {
            if let memberFilter = memberFilter, item.member != memberFilter { continue }
            if let targetFilter = targetFilter, item.record.target != targetFilter { continue }
            buckets[item.record.target, default: []].append(item)
        }
        var groups: [TargetGroup] = buckets.map { target, items in
            let sorted = items.sorted { a, b in
                if a.record.ts != b.record.ts { return a.record.ts > b.record.ts }
                if a.record.buildId != b.record.buildId { return a.record.buildId > b.record.buildId }
                return a.record.durationMs > b.record.durationMs
            }
            let latest = sorted[0]
            let success = sorted.filter { $0.record.status == "success" }.count
            let warning = sorted.filter { $0.record.status == "warning" }.count
            let failure = sorted.filter { $0.record.status == "failed" }.count
            let recent = limit == 0 ? sorted : Array(sorted.prefix(limit))
            return TargetGroup(
                target: target,
                latestStatus: latest.record.status,
                latestTs: latest.record.ts,
                latestDurationMs: latest.record.durationMs,
                artifact: latest.record.artifact,
                artifactDigest: latest.record.artifactDigest,
                errorCode: latest.record.errorCode,
                latestMember: latest.member,
                latestRoot: latest.root,
                successCount: success,
                warningCount: warning,
                failureCount: failure,
                recent: recent
            )
        }
        groups.sort { a, b in
            if a.latestTs != b.latestTs { return a.latestTs > b.latestTs }
            return a.target < b.target
        }
        return groups
    }

    /// Targets seen in scope (sorted, for the filter dropdown).
    static func availableTargets(records: [MemberRecord], memberFilter: String?) -> [String] {
        var set = Set<String>()
        for item in records {
            if let memberFilter = memberFilter, item.member != memberFilter { continue }
            set.insert(item.record.target)
        }
        return set.sorted()
    }

    // MARK: - File signature

    static func historySignature(root: URL) -> String {
        let members = detectWorkspace(root: root)
        let paths = [historyPath(root)] + members.map { historyPath($0.root) }
        var out = ""
        for path in paths {
            let part: String
            if let attrs = try? FileManager.default.attributesOfItem(atPath: path.path) {
                let size = (attrs[.size] as? NSNumber)?.uint64Value ?? 0
                let modified = (attrs[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
                let nanos = modified >= 0 ? UInt64(modified * 1_000_000_000) : 0
                part = "\(size):\(nanos)"
            } else {
                part = "-"
            }
            out += part + "|"
        }
        return out
    }

    // MARK: - Formatting

    private static let gregorianUTC: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC") ?? TimeZone(secondsFromGMT: 0)!
        calendar.locale = Locale(identifier: "en_US_POSIX")
        return calendar
    }()

    /// `ts_ms` → local `YYYY-MM-DD HH:MM:SS`.
    static func formatTimestamp(_ tsMs: UInt64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(tsMs / 1000))
        let parts = gregorianUTC.dateComponents(in: TimeZone.current, from: date)
        guard let year = parts.year, let month = parts.month, let day = parts.day,
              let hour = parts.hour, let minute = parts.minute, let second = parts.second else {
            return String(tsMs)
        }
        return String(format: "%04d-%02d-%02d %02d:%02d:%02d", year, month, day, hour, minute, second)
    }

    /// Unix ms at a fixed UTC offset (seconds) → `YYYY-MM-DD HH:MM`; pure, no process timezone.
    static func formatTimestampOffset(_ tsMs: UInt64, offsetSecs: Int64) -> String {
        let shifted = Int64(tsMs / 1000) + offsetSecs
        let date = Date(timeIntervalSince1970: TimeInterval(shifted))
        let parts = gregorianUTC.dateComponents(in: gregorianUTC.timeZone, from: date)
        guard let year = parts.year, let month = parts.month, let day = parts.day,
              let hour = parts.hour, let minute = parts.minute else {
            return String(tsMs)
        }
        return String(format: "%04d-%02d-%02d %02d:%02d", year, month, day, hour, minute)
    }

    static func formatTimestampUTC(_ tsMs: UInt64) -> String {
        formatTimestampOffset(tsMs, offsetSecs: 0)
    }

    static func localUTCOffsetSecs(_ tsMs: UInt64) -> Int64 {
        let date = Date(timeIntervalSince1970: TimeInterval(tsMs / 1000))
        return Int64(TimeZone.current.secondsFromGMT(for: date))
    }

    /// Local time plus UTC hint: `2026-12-30 01:23 (UTC 2026-12-29 17:23)` or `(UTC)`.
    static func formatTimestampLocalUTC(_ tsMs: UInt64) -> String {
        let local = formatTimestampOffset(tsMs, offsetSecs: localUTCOffsetSecs(tsMs))
        let utc = formatTimestampUTC(tsMs)
        if local == utc {
            return "\(local) (UTC)"
        }
        return "\(local) (UTC \(utc))"
    }

    static func formatDuration(_ ms: UInt64) -> String {
        if ms < 1000 {
            return "\(ms) ms"
        }
        if ms < 60_000 {
            return String(format: "%.1f s", Double(ms) / 1000.0)
        }
        let totalSeconds = ms / 1000
        return "\(totalSeconds / 60)m \(totalSeconds % 60)s"
    }
}
