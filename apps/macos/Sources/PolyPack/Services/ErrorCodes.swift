import Foundation

struct ErrorInfo: Equatable {
    let title: String
    let action: String
}

struct StderrDiagnostic: Equatable {
    let code: String
    let message: String
}

/// Loads `error-codes.json` (shared with the CLI and other desktop clients) and
/// resolves stable error codes to a localized title + suggested action.
final class ErrorCodes {
    struct Entry: Decodable {
        let zh: String
        let en: String
        let action: String
    }

    private struct CodesFile: Decodable {
        let schema: Int?
        let actionVocabulary: [String]?
        let prefixes: [String: Entry]
        let codes: [String: Entry]

        enum CodingKeys: String, CodingKey {
            case schema
            case actionVocabulary = "action_vocabulary"
            case prefixes, codes
        }
    }

    private let prefixes: [String: Entry]
    private let codes: [String: Entry]
    let actionVocabulary: [String]

    static let shared: ErrorCodes = ErrorCodes.load()

    static func load() -> ErrorCodes {
        guard let data = AppResources.data(named: "error-codes", ext: "json"),
              let file = try? JSONDecoder().decode(CodesFile.self, from: data)
        else {
            return ErrorCodes(prefixes: [:], codes: [:], actionVocabulary: [])
        }
        return ErrorCodes(prefixes: file.prefixes, codes: file.codes, actionVocabulary: file.actionVocabulary ?? [])
    }

    init(prefixes: [String: Entry], codes: [String: Entry], actionVocabulary: [String] = []) {
        self.prefixes = prefixes
        self.codes = codes
        self.actionVocabulary = actionVocabulary
    }

    var codeCount: Int { codes.count }
    var prefixCount: Int { prefixes.count }

    /// Exact `codes[code]` first, then prefix `prefixes[E_<module>]`.
    func describe(code: String, lang: String) -> ErrorInfo? {
        if let entry = codes[code] {
            return ErrorInfo(title: lang == "zh" ? entry.zh : entry.en, action: entry.action)
        }
        guard let prefix = ErrorCodes.prefixOf(code: code), let entry = prefixes[prefix] else {
            return nil
        }
        return ErrorInfo(title: lang == "zh" ? entry.zh : entry.en, action: entry.action)
    }

    func knows(code: String) -> Bool {
        if codes[code] != nil { return true }
        if let prefix = ErrorCodes.prefixOf(code: code) { return prefixes[prefix] != nil }
        return false
    }

    /// `polypack::E_CFG_0002` → `E_CFG`.
    static func prefixOf(code: String) -> String? {
        let stripped = code.hasPrefix("polypack::") ? String(code.dropFirst("polypack::".count)) : code
        guard let underscore = stripped.lastIndex(of: "_") else { return nil }
        let prefix = String(stripped[..<underscore])
        let digits = String(stripped[stripped.index(after: underscore)...])
        guard digits.count == 4, digits.allSatisfy({ $0.isASCII && $0.isNumber }), prefix.hasPrefix("E_") else {
            return nil
        }
        return prefix
    }

    /// `polypack::E_<UPPERCASE_MODULE>_<4 digits>`.
    static func isStableCode(_ code: String) -> Bool {
        guard code.hasPrefix("polypack::E_") else { return false }
        let rest = String(code.dropFirst("polypack::E_".count))
        guard let underscore = rest.lastIndex(of: "_") else { return false }
        let module = String(rest[..<underscore])
        let digits = String(rest[rest.index(after: underscore)...])
        guard !module.isEmpty, digits.count == 4 else { return false }
        let moduleOK = module.unicodeScalars.allSatisfy { $0.value >= 65 && $0.value <= 90 || $0.value == 95 }
        let digitsOK = digits.unicodeScalars.allSatisfy { $0.value >= 48 && $0.value <= 57 }
        return moduleOK && digitsOK
    }

    /// Last `[polypack::E_XXX_0000] message` diagnostic line in stderr.
    static func parseStderrDiagnostic(_ stderr: String) -> StderrDiagnostic? {
        var found: StderrDiagnostic?
        for rawLine in stderr.split(whereSeparator: \.isNewline) {
            let line = String(rawLine).trimmingCharacters(in: CharacterSet(charactersIn: " \t\r"))
            guard line.hasPrefix("[") else { continue }
            let rest = String(line.dropFirst())
            guard let range = rest.range(of: "] ") else { continue }
            let code = String(rest[..<range.lowerBound])
            let message = String(rest[range.upperBound...])
            if isStableCode(code) {
                found = StderrDiagnostic(code: code, message: message)
            }
        }
        return found
    }
}
