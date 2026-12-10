import Foundation
import KnoblerKit

/// Word-level difference between two revisions, as edits against the first one.
/// Tokens are split only at ASCII whitespace and compared as bytes, so a hunk never
/// splits a character and two spellings with different bytes are never treated as equal.
public enum SpecDiff {
    public static func edits(from base: String, to revised: String) -> [SpecEdit] {
        let old = tokens(base)
        let new = tokens(revised)
        var removed = Set<Int>()
        var inserted = Set<Int>()
        for step in new.difference(from: old) {
            switch step {
            case .remove(let offset, _, _): removed.insert(offset)
            case .insert(let offset, _, _): inserted.insert(offset)
            }
        }

        var edits: [SpecEdit] = []
        var i = 0
        var j = 0
        var position = 0
        while i < old.count || j < new.count {
            let start = position
            var replacement: [UInt8] = []
            var changed = false
            while removed.contains(i) || inserted.contains(j) {
                changed = true
                if removed.contains(i) {
                    position += old[i].count
                    i += 1
                } else {
                    replacement += new[j]
                    j += 1
                }
            }
            if changed {
                edits.append(SpecEdit(
                    range: SpecRange(startUTF8: start, endUTF8: position),
                    replacement: String(decoding: replacement, as: UTF8.self)
                ))
            }
            if i < old.count {
                position += old[i].count
                i += 1
                j += 1
            } else if j >= new.count {
                break
            }
        }
        return edits
    }

    private static func tokens(_ text: String) -> [[UInt8]] {
        var result: [[UInt8]] = []
        var current: [UInt8] = []
        var currentIsSpace = false
        for byte in text.utf8 {
            let isSpace = byte == 0x20 || byte == 0x09 || byte == 0x0D
            if byte == 0x0A || (!current.isEmpty && isSpace != currentIsSpace) {
                if !current.isEmpty { result.append(current) }
                current = []
            }
            if byte == 0x0A {
                result.append([byte])
                continue
            }
            currentIsSpace = isSpace
            current.append(byte)
        }
        if !current.isEmpty { result.append(current) }
        return result
    }
}

/// Co-editing engine for specs and plans (Markdown with optional Mermaid fences).
///
/// The owner and the agent edit the SAME document. Nothing changes the accepted text until
/// a tracked change is accepted. The owner types in `ownerText` (accepted text plus the
/// owner's own pending changes); the agent's edits arrive as ranges against `baseRevision`.
/// The daemon owns committed state; this is the client-side projection (MAC-09).
public final class SpecCoEditor {
    public private(set) var baseText: String
    public private(set) var baseRevision: UInt64
    public private(set) var changes: [SpecTrackedChange] = []
    private var lastOrder = 0

    public init(baseText: String, baseRevision: UInt64 = 0) {
        self.baseText = baseText
        self.baseRevision = baseRevision
    }

    /// Accepted text with every pending change applied.
    public var workingText: String { Self.apply(changes, to: baseText) }

    /// Accepted text with only the owner's pending changes applied: what the owner types in.
    public var ownerText: String { Self.apply(changes.filter { $0.author == .owner }, to: baseText) }

    public func change(withID id: String) -> SpecTrackedChange? {
        changes.first { $0.id == id }
    }

    // MARK: - Edits

    /// Replaces the owner's pending changes with the difference between the accepted text and
    /// `draft`. Atomic: on a conflict with an agent change nothing is modified.
    public func setOwnerText(_ draft: String) throws {
        let edits = SpecDiff.edits(from: baseText, to: draft)
        let others = changes.filter { $0.author != .owner }
        try validate(edits, against: others)
        let previous = changes.filter { $0.author == .owner }
        var next = others
        for edit in edits {
            if let same = previous.first(where: {
                $0.range == edit.range && SpecUTF8.sameBytes($0.replacement, edit.replacement)
            }) {
                next.append(same)
            } else {
                next.append(track(edit, author: .owner))
            }
        }
        changes = Self.ordered(next)
    }

    /// Adds an agent revision made against `revision` as tracked changes. All or nothing.
    public func applyAgentEdits(_ edits: [SpecEdit], againstRevision revision: UInt64) throws {
        guard revision == baseRevision else { throw SpecsCopy.staleError }
        try validate(edits, against: changes)
        let added = edits.map { track($0, author: .agent) }
        changes = Self.ordered(changes + added)
    }

    // MARK: - Review

    /// Folds one change into the accepted text and moves the others with it.
    @discardableResult
    public func accept(changeID: String) -> Bool {
        guard let accepted = change(withID: changeID) else { return false }
        let delta = accepted.replacement.utf8.count - accepted.range.length
        baseText = Self.apply([accepted], to: baseText)
        baseRevision += 1
        changes = changes.compactMap { other in
            guard other.order != accepted.order else { return nil }
            var moved = other
            let follows: Bool
            if !accepted.range.isEmpty {
                follows = other.range.startUTF8 >= accepted.range.endUTF8
            } else if other.range.startUTF8 == accepted.range.startUTF8 {
                follows = !other.range.isEmpty || other.order > accepted.order
            } else {
                follows = other.range.startUTF8 > accepted.range.startUTF8
            }
            if follows {
                moved.range.startUTF8 += delta
                moved.range.endUTF8 += delta
            }
            return moved
        }
        changes = Self.ordered(changes)
        return true
    }

    @discardableResult
    public func reject(changeID: String) -> Bool {
        guard let index = changes.firstIndex(where: { $0.id == changeID }) else { return false }
        changes.remove(at: index)
        return true
    }

    public func acceptAll() {
        while let first = changes.first {
            _ = accept(changeID: first.id)
        }
    }

    public func rejectAll() {
        changes.removeAll()
    }

    /// The accepted text interleaved with inserted and deleted runs, in document order.
    public func inlineSegments() -> [SpecInlineSegment] {
        let bytes = Array(baseText.utf8)
        var segments: [SpecInlineSegment] = []
        var position = 0
        func unchanged(to end: Int) {
            guard end > position else { return }
            segments.append(SpecInlineSegment(
                text: String(decoding: bytes[position..<end], as: UTF8.self),
                style: .unchanged
            ))
        }
        for change in changes {
            unchanged(to: change.range.startUTF8)
            if !change.range.isEmpty {
                segments.append(SpecInlineSegment(
                    text: String(decoding: bytes[change.range.startUTF8..<change.range.endUTF8], as: UTF8.self),
                    style: .deleted,
                    author: change.author,
                    changeID: change.id
                ))
            }
            if !change.replacement.isEmpty {
                segments.append(SpecInlineSegment(
                    text: change.replacement,
                    style: .inserted,
                    author: change.author,
                    changeID: change.id
                ))
            }
            position = max(position, change.range.endUTF8)
        }
        unchanged(to: bytes.count)
        return segments
    }

    // MARK: - KCP

    /// The `changes` object of `plan.revise`: the accepted text and every pending change.
    public func reviseChanges(documentID: String) -> JSONObject {
        [
            "document_id": .string(documentID),
            "base_revision": .number(Decimal(baseRevision)),
            "markdown": .string(baseText),
            "changes": .array(changes.map { change in
                .object([
                    "id": .string(change.id),
                    "author": .string(change.author.rawValue),
                    "kind": .string(change.kind.rawValue),
                    "start_utf8": .number(Decimal(change.range.startUTF8)),
                    "end_utf8": .number(Decimal(change.range.endUTF8)),
                    "replacement": .string(change.replacement),
                ])
            }),
        ]
    }

    // MARK: - Internals

    private func track(_ edit: SpecEdit, author: SpecAuthor) -> SpecTrackedChange {
        lastOrder += 1
        return SpecTrackedChange(order: lastOrder, author: author, range: edit.range, replacement: edit.replacement)
    }

    private func validate(_ edits: [SpecEdit], against pending: [SpecTrackedChange]) throws {
        let bytes = Array(baseText.utf8)
        for (index, edit) in edits.enumerated() {
            guard edit.range.startUTF8 <= edit.range.endUTF8,
                  SpecUTF8.isBoundary(edit.range.startUTF8, in: bytes),
                  SpecUTF8.isBoundary(edit.range.endUTF8, in: bytes) else {
                throw SpecsCopy.outOfBoundsError
            }
            guard SpecUTF8.isClean(edit.replacement) else { throw SpecsCopy.bidiError }
            if pending.contains(where: { $0.range.conflicts(with: edit.range) })
                || edits[(index + 1)...].contains(where: { $0.range.conflicts(with: edit.range) }) {
                throw SpecsCopy.overlapError
            }
        }
    }

    private static func ordered(_ changes: [SpecTrackedChange]) -> [SpecTrackedChange] {
        changes.sorted {
            ($0.range.startUTF8, $0.range.isEmpty ? 0 : 1, $0.order)
                < ($1.range.startUTF8, $1.range.isEmpty ? 0 : 1, $1.order)
        }
    }

    /// Applies non-conflicting changes, already in document order, byte for byte.
    private static func apply(_ changes: [SpecTrackedChange], to base: String) -> String {
        let bytes = Array(base.utf8)
        var result: [UInt8] = []
        var position = 0
        for change in changes {
            if change.range.startUTF8 > position {
                result += bytes[position..<change.range.startUTF8]
            }
            result += Array(change.replacement.utf8)
            position = max(position, change.range.endUTF8)
        }
        result += bytes[position...]
        return String(decoding: result, as: UTF8.self)
    }
}
