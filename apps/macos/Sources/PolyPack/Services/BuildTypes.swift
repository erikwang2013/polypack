import Foundation

enum StageStatus: String, Equatable {
    case pending, running, done, warning, failed, skipped, cancelled
}

/// Per-target pipeline phase; raw order is the advance direction.
enum TargetPhase: Int, Comparable, Equatable {
    case planned = 0, probed, compiled, uiBundled, packaged, signed, verified, done, skipped, cancelled, failed

    static func < (lhs: TargetPhase, rhs: TargetPhase) -> Bool {
        lhs.rawValue < rhs.rawValue
    }

    var isTerminal: Bool {
        self == .done || self == .skipped || self == .cancelled || self == .failed
    }

    var labelKey: String {
        switch self {
        case .planned: return "build.stage_plan"
        case .probed: return "build.stage_probe"
        case .compiled: return "build.stage_compile"
        case .uiBundled: return "build.stage_bundle"
        case .packaged: return "build.stage_package"
        case .signed: return "build.stage_sign"
        case .verified: return "build.stage_verify"
        case .done: return "state.succeeded"
        case .skipped: return "state.skipped"
        case .cancelled: return "state.cancelled"
        case .failed: return "state.failed"
        }
    }
}

enum BuildStage {
    static let order: [String] = ["plan", "probe", "compile", "bundle", "package", "sign", "verify"]

    static func labelKey(_ stage: String) -> String {
        switch stage {
        case "plan": return "build.stage_plan"
        case "probe": return "build.stage_probe"
        case "compile": return "build.stage_compile"
        case "bundle": return "build.stage_bundle"
        case "package": return "build.stage_package"
        case "sign": return "build.stage_sign"
        case "verify": return "build.stage_verify"
        case "budget": return "build.stage_budget"
        default: return "state.running"
        }
    }
}

struct PluginGrant: Equatable {
    var plugin: String
    var fsRead: [String]
    var fsWrite: [String]
    var net: [String]
}

struct WarningItem: Equatable {
    var stage: String
    var message: String
    var skippedTarget: String?
}

struct BudgetInfo: Equatable {
    var target: String
    var format: String
    var bytes: UInt64
    var limit: UInt64
    var policy: String
    var code: String?

    var exceeded: Bool { code != nil || bytes > limit }
}

struct ArtifactItem: Equatable {
    var target: String
    var format: String
    var bytes: UInt64
    var path: String?
}

struct SignedItem: Equatable {
    var target: String
    var profile: String
}

struct VerifyResult: Equatable {
    var checker: String
    var ok: Bool
}

struct PublishedItem: Equatable {
    var channel: String
    var submission: String
}

struct Failure: Equatable {
    var stage: String
    var code: String?
    var hint: String?
    var message: String
}

struct TargetState: Equatable {
    var id: String
    var phase: TargetPhase = .planned
    var compileCached: Bool?
    var bundleCached: Bool?
    var format: String?
    var bytes: UInt64?
    var budget: BudgetInfo?
    var signedProfile: String?
    var verifyResults: [VerifyResult] = []
    var skippedReason: String?
    var failure: Failure?

    var hasOutput: Bool {
        format != nil || signedProfile != nil || !verifyResults.isEmpty
    }

    mutating func advance(_ phase: TargetPhase) {
        if !self.phase.isTerminal && phase > self.phase {
            self.phase = phase
        }
    }
}

enum TaskStatus: String, Equatable {
    case done, warning, failed, cancelled
}

struct BuildOutcome: Equatable {
    var status: TaskStatus
    var exitCode: Int32?
    var error: Failure?
    var stderrTail: String
}
