import Foundation
import Security

enum KeychainError: Error, Equatable {
    case unavailable(String)
    case notFound
    case other(String)
}

enum KeychainAvailability: Equatable {
    case available
    case unavailable(String)
}

/// Abstract keychain backend so SigningView and tests do not touch the real
/// system keychain unless running in the app.
protocol KeychainBackend {
    func probe() -> KeychainAvailability
    func get(account: String) throws -> String
    func set(account: String, value: String) throws
    func delete(account: String) throws
}

/// Keychain naming shared with the CLI: service `polypack`, account = profile.
enum Keychain {
    static let service = "polypack"
    static let probeAccount = "polypack-probe"
    static let vaultTokenAccount = "vault-token"

    static func errorText(_ error: KeychainError, lang: String) -> String {
        let zh = lang == "zh"
        switch error {
        case .unavailable(let reason):
            return zh ? "系统钥匙串不可用：\(reason)" : "System keychain unavailable: \(reason)"
        case .notFound:
            return zh ? "钥匙串中没有该档案的条目" : "No keychain entry for this profile"
        case .other(let reason):
            return zh ? "钥匙串操作失败：\(reason)" : "Keychain operation failed: \(reason)"
        }
    }
}

/// macOS Keychain via Security framework (`kSecClassGenericPassword`).
final class SecurityKeychain: KeychainBackend {
    private let service: String

    init(service: String = Keychain.service) {
        self.service = service
    }

    private func baseQuery(account: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account
        ]
    }

    private func statusMessage(_ status: OSStatus) -> String {
        if let message = SecCopyErrorMessageString(status, nil) as String? {
            return "\(message) (\(status))"
        }
        return "OSStatus \(status)"
    }

    /// Read-only probe: never creates a keychain item.
    func probe() -> KeychainAvailability {
        var query = baseQuery(account: Keychain.probeAccount)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        switch status {
        case errSecSuccess, errSecItemNotFound:
            return .available
        default:
            return .unavailable(statusMessage(status))
        }
    }

    func get(account: String) throws -> String {
        var query = baseQuery(account: account)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecItemNotFound { throw KeychainError.notFound }
        guard status == errSecSuccess else { throw KeychainError.other(statusMessage(status)) }
        guard let data = item as? Data, let text = String(data: data, encoding: .utf8) else {
            throw KeychainError.other("stored value is not valid UTF-8")
        }
        return text
    }

    func set(account: String, value: String) throws {
        let data = Data(value.utf8)
        let query = baseQuery(account: account)
        let attributes: [String: Any] = [kSecValueData as String: data]
        let updateStatus = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
        if updateStatus == errSecSuccess { return }
        if updateStatus != errSecItemNotFound {
            throw KeychainError.other(statusMessage(updateStatus))
        }
        var add = query
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        let addStatus = SecItemAdd(add as CFDictionary, nil)
        if addStatus == errSecSuccess { return }
        if addStatus == errSecDuplicateItem {
            let retry = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
            if retry == errSecSuccess { return }
            throw KeychainError.other(statusMessage(retry))
        }
        throw KeychainError.other(statusMessage(addStatus))
    }

    func delete(account: String) throws {
        let status = SecItemDelete(baseQuery(account: account) as CFDictionary)
        if status == errSecSuccess || status == errSecItemNotFound { return }
        throw KeychainError.other(statusMessage(status))
    }
}

/// In-memory backend for tests and previews. Thread-safe; never persists.
final class MemoryKeychain: KeychainBackend {
    private let lock = NSLock()
    private var entries: [String: String] = [:]
    private var unavailableReason: String?
    private var errorOnGet: String?

    init() {}

    func setUnavailable(_ reason: String?) {
        lock.lock()
        unavailableReason = reason
        lock.unlock()
    }

    func setErrorOnGet(_ reason: String?) {
        lock.lock()
        errorOnGet = reason
        lock.unlock()
    }

    func insert(account: String, value: String) {
        lock.lock()
        entries[account] = value
        lock.unlock()
    }

    func contains(account: String) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return entries[account] != nil
    }

    func accounts() -> [String] {
        lock.lock()
        defer { lock.unlock() }
        return entries.keys.sorted()
    }

    func probe() -> KeychainAvailability {
        lock.lock()
        defer { lock.unlock() }
        if let reason = unavailableReason { return .unavailable(reason) }
        return .available
    }

    func get(account: String) throws -> String {
        lock.lock()
        defer { lock.unlock() }
        if let reason = unavailableReason { throw KeychainError.unavailable(reason) }
        if let reason = errorOnGet { throw KeychainError.other(reason) }
        guard let value = entries[account] else { throw KeychainError.notFound }
        return value
    }

    func set(account: String, value: String) throws {
        lock.lock()
        defer { lock.unlock() }
        if let reason = unavailableReason { throw KeychainError.unavailable(reason) }
        entries[account] = value
    }

    func delete(account: String) throws {
        lock.lock()
        defer { lock.unlock() }
        if let reason = unavailableReason { throw KeychainError.unavailable(reason) }
        entries.removeValue(forKey: account)
    }
}
