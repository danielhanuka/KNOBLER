import Foundation
import KnoblerKit

/// One labelled value row. `isCode` values (paths, commands) render left-to-right inside the RTL layout.
public struct PhoneRow: Equatable, Sendable {
    public let label: String
    public let value: String
    public let isCode: Bool
}

public struct PhonePlanScreen: Equatable, Sendable {
    public let revision: Revision
    public let stateLabel: String?
    public let rows: [PhoneRow]
    public let isEmpty: Bool
    public let canPropose: Bool
    public let canApprove: Bool
    public let canReject: Bool
    public let canStart: Bool
}

public enum PhoneDiffLineKind: Equatable, Sendable { case added, removed, header, context }

public struct PhoneDiffLine: Equatable, Sendable {
    public let text: String
    public let kind: PhoneDiffLineKind
}

public struct PhoneDiffScreen: Equatable, Sendable {
    public let revision: Revision
    public let lines: [PhoneDiffLine]
    public let checkCommand: String?
    public let checkExitCode: Int?
    public var isEmpty: Bool { lines.isEmpty }
}

public struct PhoneStatusScreen: Equatable, Sendable {
    public let revision: Revision
    public let sequence: SequenceNumber
    public let isConnected: Bool
    public let projectName: String?
    public let runStateLabel: String?
    public let stepCount: Int
    public let workPreservedNotice: String?
    public let canStop: Bool
    public let errorCopy: HebrewErrorCopy?
}

/// Pure projections of `KnoblerSessionState` into the iPhone screens. The rows use the same catalog labels,
/// order and values as the Mac proposal card, so both clients show identical content at the same revision.
public enum PhoneScreens {
    public static func plan(state: KnoblerSessionState, isConnected: Bool, isBusy: Bool) -> PhonePlanScreen {
        let proposal = state.latestProposal
        var rows: [PhoneRow] = []
        if let proposal {
            if !proposal.paths.isEmpty {
                rows.append(PhoneRow(label: HebrewCatalog.UI.pathsLabel, value: proposal.paths.joined(separator: ", "), isCode: true))
            }
            if !proposal.specialists.isEmpty {
                rows.append(PhoneRow(label: HebrewCatalog.UI.specialistsLabel, value: proposal.specialists.joined(separator: ", "), isCode: true))
            }
            if !proposal.expectedEvidence.isEmpty {
                rows.append(PhoneRow(label: HebrewCatalog.UI.evidenceLabel, value: proposal.expectedEvidence.joined(separator: ", "), isCode: true))
            }
            rows.append(PhoneRow(label: HebrewCatalog.UI.budgetLabel, value: "$\(proposal.budgetUSD)", isCode: true))
        }
        let idle = isConnected && !isBusy
        return PhonePlanScreen(
            revision: state.currentRev,
            stateLabel: proposal.map { HebrewCatalog.label(for: $0.state) },
            rows: rows,
            isEmpty: proposal == nil,
            canPropose: idle,
            canApprove: idle && proposal?.state == .proposed,
            canReject: idle && proposal?.state == .proposed,
            canStart: idle && proposal?.state == .approved
        )
    }

    public static func diff(state: KnoblerSessionState) -> PhoneDiffScreen {
        let record = state.latestDiff
        let text = record?.unifiedDiff ?? ""
        let lines = text.isEmpty ? [] : text.split(separator: "\n", omittingEmptySubsequences: false)
            .map { PhoneDiffLine(text: String($0), kind: kind(ofDiffLine: String($0))) }
        return PhoneDiffScreen(
            revision: state.currentRev,
            lines: lines,
            checkCommand: record?.check?.command,
            checkExitCode: record?.check?.exitCode
        )
    }

    public static func status(state: KnoblerSessionState, isConnected: Bool) -> PhoneStatusScreen {
        let run = state.activeRun
        let preserved = run.map { $0.state == .stopped && $0.workPreserved } ?? false
        return PhoneStatusScreen(
            revision: state.currentRev,
            sequence: state.lastSeq,
            isConnected: isConnected,
            projectName: state.activeProject?.name,
            runStateLabel: run.map { HebrewCatalog.label(for: $0.state) },
            stepCount: run?.steps.count ?? 0,
            workPreservedNotice: preserved ? HebrewCatalog.UI.workPreservedNotice : nil,
            canStop: isConnected,
            errorCopy: state.lastError?.copy
        )
    }

    static func kind(ofDiffLine line: String) -> PhoneDiffLineKind {
        if line.hasPrefix("+++") || line.hasPrefix("---") || line.hasPrefix("@@") || line.hasPrefix("diff ") { return .header }
        if line.hasPrefix("+") { return .added }
        if line.hasPrefix("-") { return .removed }
        return .context
    }
}
