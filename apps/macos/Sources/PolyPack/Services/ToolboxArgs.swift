import Foundation

/// Toolbox argv builders: clean, scan, dev preview, device preview.
/// Mirrors `apps/linux/src/toolbox/{clean,scan,dev,preview}.rs`.

enum ToolboxArgs {
    // MARK: - Clean

    struct CleanSelection: Equatable {
        var cache = false
        var artifacts = false
        var packages = false
        var all = false

        static let defaultSelection = CleanSelection(cache: true, artifacts: true, packages: true, all: false)
    }

    static func cleanArgs(_ selection: CleanSelection, yes: Bool) throws -> [String] {
        var args = ["clean"]
        if selection.all {
            args.append("--all")
        } else {
            if selection.cache { args.append("--cache") }
            if selection.artifacts || selection.packages { args.append("--artifacts") }
            if args.count == 1 {
                throw ServiceError(zh: "至少选择缓存或产物中的一项", en: "Select at least one of cache or artifacts")
            }
        }
        if yes { args.append("--yes") }
        return args
    }

    // MARK: - Scan / hook

    static func scanArgs(dir: String, history: Bool) throws -> [String] {
        let path = try LocalPath.required(dir, zh: "扫描目录", en: "Scan directory")
        var args = ["scan", "--dir", path]
        if history { args.append("--history") }
        return args
    }

    static func installHookArgs(dir: String) throws -> [String] {
        let path = try LocalPath.required(dir, zh: "扫描目录", en: "Scan directory")
        return ["scan", "--dir", path, "--install-hook"]
    }

    // MARK: - Dev preview

    static let defaultHost = "127.0.0.1"
    static let defaultPort = 5173

    static func validateDevConfig(host: String, port: String) throws -> (host: String, port: Int) {
        let hostValue = host.trimmingCharacters(in: .whitespacesAndNewlines)
        if hostValue.isEmpty {
            throw ServiceError(zh: "监听地址不能为空", en: "Listen address is required")
        }
        let badHostChars = CharacterSet.whitespacesAndNewlines.union(.controlCharacters).union(CharacterSet(charactersIn: ":/\\[]?#@\"'"))
        if hostValue.unicodeScalars.contains(where: { badHostChars.contains($0) }) {
            throw ServiceError(
                zh: "监听地址非法：\(hostValue)（示例：127.0.0.1；不支持 IPv6 方括号）",
                en: "Invalid listen address: \(hostValue) (e.g. 127.0.0.1; IPv6 brackets are not supported)"
            )
        }
        let raw = port.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty, raw.allSatisfy({ $0.isASCII && $0.isNumber }), let parsed = Int(raw), parsed >= 1, parsed <= 65535 else {
            throw ServiceError(zh: "端口需为 1–65535 的数字：\(raw)", en: "Port must be a number from 1 to 65535: \(raw)")
        }
        return (hostValue, parsed)
    }

    static func devArgs(configPath: String, host: String, port: String) throws -> [String] {
        if configPath.isEmpty {
            throw ServiceError(zh: "缺少工程配置路径（请先打开工程）", en: "Missing project config path (open a project first)")
        }
        let checked = try validateDevConfig(host: host, port: port)
        return ["dev", "--config", configPath, "--host", checked.host, "--port", String(checked.port)]
    }

    // MARK: - Device preview (plan only)

    private static let previewProviders: [(alias: String, canonical: String)] = [
        ("firebase-test-lab", "firebase-test-lab"), ("firebase", "firebase-test-lab"),
        ("browserstack-app-automate", "browserstack-app-automate"), ("browserstack", "browserstack-app-automate"),
        ("aws-device-farm", "aws-device-farm"), ("aws", "aws-device-farm"),
        ("self-hosted", "self-hosted"), ("self", "self-hosted")
    ]

    private static func validComponent(_ value: String) -> Bool {
        !value.isEmpty && value != "." && value != ".." && !value.contains("/") && !value.contains("\\")
            && !value.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) })
    }

    static func validateDeviceExpr(_ raw: String) throws -> (expr: String, provider: String, deviceId: String) {
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.isEmpty {
            throw ServiceError(
                zh: "请填写设备表达式 <provider>/<device-id>/<os>[/<target>]",
                en: "Enter a device expression <provider>/<device-id>/<os>[/<target>]"
            )
        }
        let parts = value.split(separator: "/", omittingEmptySubsequences: false).map(String.init)
        guard parts.count == 3 || parts.count == 4 else {
            throw ServiceError(
                zh: "设备表达式非法：\(value)（需要 <provider>/<device-id>/<os>[/<target>]）",
                en: "Invalid device expression: \(value) (expected <provider>/<device-id>/<os>[/<target>])"
            )
        }
        guard let canonical = previewProviders.first(where: { $0.alias == parts[0] })?.canonical else {
            throw ServiceError(
                zh: "未知设备 provider：\(parts[0])（可用：firebase-test-lab、browserstack-app-automate、aws-device-farm、self-hosted）",
                en: "Unknown device provider: \(parts[0]) (available: firebase-test-lab, browserstack-app-automate, aws-device-farm, self-hosted)"
            )
        }
        let os = parts[2]
        let target = parts.count == 4 ? parts[3] : os
        for (kind, part) in [("device-id", parts[1]), ("os", os), ("target", target)] where !validComponent(part) {
            throw ServiceError(zh: "设备表达式 \(kind) 非法：\(part.debugDescription)", en: "Invalid device expression \(kind): \(part.debugDescription)")
        }
        return (value, canonical, parts[1])
    }

    static func previewArgs(devices: [String], timeout: String = "900", at: String = "0") throws -> [String] {
        let timeoutRaw = timeout.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !timeoutRaw.isEmpty else {
            throw ServiceError(zh: "租约时长不能为空", en: "Lease timeout is required")
        }
        guard timeoutRaw.allSatisfy({ $0.isASCII && $0.isNumber }), let timeoutValue = Int(timeoutRaw), timeoutValue > 0 else {
            throw ServiceError(zh: "租约时长需为正整数秒：\(timeoutRaw)", en: "Lease timeout must be a positive whole number of seconds: \(timeoutRaw)")
        }
        let atRaw = at.trimmingCharacters(in: .whitespacesAndNewlines)
        let atValue: Int
        if atRaw.isEmpty {
            atValue = 0
        } else {
            guard atRaw.allSatisfy({ $0.isASCII && $0.isNumber }), let parsed = Int(atRaw) else {
                throw ServiceError(zh: "计划起点需为非负整数秒：\(atRaw)", en: "Plan start must be a non-negative whole number of seconds: \(atRaw)")
            }
            atValue = parsed
        }
        guard atValue <= Int.max - timeoutValue else {
            throw ServiceError(zh: "租约到期时间溢出（请减小 --at / --timeout）", en: "Lease expiry overflows (reduce --at / --timeout)")
        }
        let cleaned = devices.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        if cleaned.isEmpty {
            throw ServiceError(
                zh: "设备列表为空：至少添加一条 --device <provider>/<device-id>/<os>[/<target>]",
                en: "Device list is empty: add at least one --device <provider>/<device-id>/<os>[/<target>]"
            )
        }
        var seen: [String] = []
        var args = ["preview", "--dry-run"]
        for raw in cleaned {
            let checked = try validateDeviceExpr(raw)
            let key = "\(checked.provider)/\(checked.deviceId)"
            if seen.contains(key) {
                throw ServiceError(
                    zh: "设备重复租用：\(key)（同池内每台设备只能出现一次）",
                    en: "Duplicate device: \(key) (each device may appear only once per pool)"
                )
            }
            seen.append(key)
            args.append(contentsOf: ["--device", checked.expr])
        }
        args.append(contentsOf: ["--timeout", String(timeoutValue), "--at", String(atValue)])
        return args
    }
}
