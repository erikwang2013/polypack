import Foundation

/// `polypack config validate --json` target reachability row.
struct TargetReachability: Equatable {
    let id: String
    let reachable: Bool
    let reason: String?
}

/// Config diagnostic (same shape as the CLI `Diagnostic`).
struct ConfigError: Equatable {
    let code: String
    let message: String
    let hint: String?
}

/// Parsed `config_validate` event: validity, summary, reachability and errors.
struct ConfigValidation: Equatable {
    var valid: Bool
    var config: String
    var packageName: String
    var packageVersion: String
    var workspaceMembers: [String]
    var targets: [TargetReachability]
    var errors: [ConfigError]

    /// Extract the LAST `config_validate` event from a `--json` stream.
    static func fromEvents(_ events: [JSONValue]) -> ConfigValidation? {
        for event in events.reversed() where event["event"]?.stringValue == "config_validate" {
            if let parsed = fromEvent(event) { return parsed }
        }
        return nil
    }

    static func fromEvent(_ event: JSONValue) -> ConfigValidation? {
        guard event.objectValue != nil, let validValue = event["valid"]?.boolValue else { return nil }
        let package = event["package"]
        let workspace = event["workspace"]
        var members: [String] = []
        if let items = workspace?["members"]?.arrayValue {
            for item in items {
                if let path = item.stringValue {
                    members.append(path)
                } else if item.objectValue != nil {
                    let id = item.nonEmpty("id") ?? ""
                    let path = item.nonEmpty("path") ?? ""
                    members.append(path.isEmpty ? id : path)
                }
            }
        }
        let targets: [TargetReachability] = (event["targets"]?.arrayValue ?? []).compactMap { item in
            guard let id = item.nonEmpty("id") else { return nil }
            return TargetReachability(
                id: id,
                reachable: item.bool("reachable", default: false),
                reason: item.nonEmpty("reason")
            )
        }
        let errors: [ConfigError] = (event["errors"]?.arrayValue ?? []).compactMap { item in
            guard let code = item.nonEmpty("code"), let message = item.nonEmpty("message") else { return nil }
            return ConfigError(code: code, message: message, hint: item.nonEmpty("hint"))
        }
        return ConfigValidation(
            valid: validValue,
            config: event.str("config", default: ""),
            packageName: package?["name"]?.stringValue ?? "",
            packageVersion: package?["version"]?.stringValue ?? "",
            workspaceMembers: members,
            targets: targets,
            errors: errors
        )
    }

    static func args(config: String) -> [String] {
        ["config", "validate", "--config", config]
    }
}
