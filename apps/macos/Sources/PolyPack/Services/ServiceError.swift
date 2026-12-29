import Foundation

/// Bilingual error raised by the service layer; the UI picks the language.
struct ServiceError: Error, Equatable, LocalizedError {
    let zh: String
    let en: String

    func text(lang: String) -> String {
        lang == "zh" ? zh : en
    }

    var errorDescription: String? { en }

    /// Human-readable description of any thrown error.
    static func describe(_ error: Error, lang: String) -> String {
        if let service = error as? ServiceError {
            return service.text(lang: lang)
        }
        return error.localizedDescription
    }
}
