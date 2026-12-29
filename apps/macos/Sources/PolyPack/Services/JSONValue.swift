import Foundation
import CoreFoundation

/// Minimal dynamic JSON model for the sidecar's JSON Lines event stream.
/// Service layer only: no SwiftUI imports.
enum JSONValue: Equatable, Sendable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([JSONValue])
    case object([String: JSONValue])
}

// MARK: - Parsing / encoding

extension JSONValue {
    init?(data: Data) {
        guard let any = try? JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed]) else {
            return nil
        }
        self.init(any: any)
    }

    init?(string: String) {
        guard let data = string.data(using: .utf8) else { return nil }
        self.init(data: data)
    }

    init(any: Any) {
        if any is NSNull {
            self = .null
        } else if let number = any as? NSNumber {
            if CFGetTypeID(number) == CFBooleanGetTypeID() {
                self = .bool(number.boolValue)
            } else {
                self = .number(number.doubleValue)
            }
        } else if let text = any as? String {
            self = .string(text)
        } else if let items = any as? [Any] {
            self = .array(items.map { JSONValue(any: $0) })
        } else if let dict = any as? [String: Any] {
            self = .object(dict.mapValues { JSONValue(any: $0) })
        } else {
            self = .null
        }
    }

    var foundation: Any {
        switch self {
        case .null:
            return NSNull()
        case .bool(let value):
            return value
        case .number(let value):
            // Keep integral values integral so timestamps do not print as "1.7e12".
            if value.isFinite, value == value.rounded(), abs(value) <= 9_007_199_254_740_992 {
                return Int64(value)
            }
            return value
        case .string(let value):
            return value
        case .array(let items):
            return items.map { $0.foundation }
        case .object(let dict):
            return dict.mapValues { $0.foundation }
        }
    }

    func encoded(pretty: Bool = false) -> String {
        var options: JSONSerialization.WritingOptions = [.sortedKeys, .withoutEscapingSlashes, .fragmentsAllowed]
        if pretty { options.insert(.prettyPrinted) }
        guard JSONSerialization.isValidJSONObject(foundation) || isFragment,
              let data = try? JSONSerialization.data(withJSONObject: foundation, options: options),
              let text = String(data: data, encoding: .utf8)
        else { return "{}" }
        return text
    }

    private var isFragment: Bool {
        switch self {
        case .array, .object: return true
        default: return false
        }
    }
}

// MARK: - Accessors

extension JSONValue {
    subscript(key: String) -> JSONValue? {
        if case .object(let dict) = self { return dict[key] }
        return nil
    }

    var isNull: Bool {
        if case .null = self { return true }
        return false
    }

    var stringValue: String? {
        if case .string(let value) = self { return value }
        return nil
    }

    var boolValue: Bool? {
        if case .bool(let value) = self { return value }
        return nil
    }

    var doubleValue: Double? {
        if case .number(let value) = self { return value }
        return nil
    }

    var intValue: Int? {
        guard case .number(let value) = self, value.isFinite, value >= -9_007_199_254_740_992, value <= 9_007_199_254_740_992 else {
            return nil
        }
        return Int(value)
    }

    var uint64Value: UInt64? {
        guard case .number(let value) = self, value.isFinite, value >= 0, value <= 9_007_199_254_740_992 else {
            return nil
        }
        return UInt64(value)
    }

    var arrayValue: [JSONValue]? {
        if case .array(let items) = self { return items }
        return nil
    }

    var objectValue: [String: JSONValue]? {
        if case .object(let dict) = self { return dict }
        return nil
    }

    var stringArray: [String] {
        arrayValue?.compactMap { $0.stringValue } ?? []
    }

    /// Non-empty string field, or nil (mirrors Linux `str_field`).
    func nonEmpty(_ key: String) -> String? {
        guard let text = self[key]?.stringValue, !text.isEmpty else { return nil }
        return text
    }

    func str(_ key: String, default fallback: String = "") -> String {
        self[key]?.stringValue ?? fallback
    }

    func bool(_ key: String, default fallback: Bool = false) -> Bool {
        self[key]?.boolValue ?? fallback
    }

    func uint64(_ key: String, default fallback: UInt64 = 0) -> UInt64 {
        self[key]?.uint64Value ?? fallback
    }

    func int(_ key: String, default fallback: Int = 0) -> Int {
        self[key]?.intValue ?? fallback
    }

    func strings(_ key: String) -> [String] {
        self[key]?.stringArray ?? []
    }
}
