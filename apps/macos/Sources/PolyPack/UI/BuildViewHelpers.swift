import SwiftUI

extension BuildView {
    func emptyToNil(_ value: String) -> String? {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    func failureText(_ failure: Failure) -> String {
        var parts: [String] = []
        if let code = failure.code, !code.isEmpty { parts.append(code) }
        if !failure.message.isEmpty { parts.append(failure.message) }
        if let hint = failure.hint, !hint.isEmpty { parts.append(hint) }
        return parts.joined(separator: " · ")
    }

    func targetIcon(_ phase: TargetPhase, running: Bool) -> String {
        switch phase {
        case .done: return "checkmark.circle.fill"
        case .failed: return "xmark.octagon.fill"
        case .skipped: return "minus.circle"
        case .cancelled: return "slash.circle"
        default: return running ? "arrow.triangle.2.circlepath" : "circle"
        }
    }

    func targetColor(_ phase: TargetPhase, running: Bool) -> Color {
        switch phase {
        case .done: return Brand.green
        case .failed: return Brand.rose
        case .skipped: return Brand.amber
        case .cancelled: return .secondary
        default: return running ? Brand.cyan : .secondary
        }
    }
}
