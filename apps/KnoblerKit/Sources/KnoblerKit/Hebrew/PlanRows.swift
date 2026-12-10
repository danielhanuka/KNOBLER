import Foundation

/// One labeled row of the plan card: a Hebrew label and one or more values.
/// `direction` is the paragraph direction of each value (first strong character, RTL when neutral),
/// so a Hebrew goal reads right to left while a path or an executor id stays left to right.
public struct PlanRow: Equatable, Identifiable, Sendable {
    public var id: String { label }
    public let label: String
    public let values: [PlanRowValue]
}

public struct PlanRowValue: Equatable, Sendable {
    public let text: String
    public let direction: ParagraphDirection
    /// Step id for the steps row, so a view can attach live progress to it.
    public let stepId: String?
}

public enum PlanRows {
    /// goal, executor, write boundary, network, budget, steps: the plan as the owner reads it.
    /// A row the daemon sent no data for is shown with a dash, never silently dropped.
    public static func rows(for plan: PlanProposal) -> [PlanRow] {
        func values(_ items: [String]) -> [PlanRowValue] {
            let usable = items.filter { !$0.isEmpty }
            return (usable.isEmpty ? ["—"] : usable).map {
                PlanRowValue(text: $0, direction: HebrewBidi.firstStrongDirection(of: $0), stepId: nil)
            }
        }
        let stepValues: [PlanRowValue] = plan.steps.isEmpty
            ? values([])
            : plan.steps.map {
                let text = "\($0.id) · \($0.title)"
                return PlanRowValue(text: text, direction: HebrewBidi.firstStrongDirection(of: $0.title), stepId: $0.id)
            }
        return [
            PlanRow(label: HebrewCatalog.UI.planGoal, values: values([plan.goal])),
            PlanRow(label: HebrewCatalog.UI.planExecutor, values: values([plan.executor])),
            PlanRow(label: HebrewCatalog.UI.planWriteBoundary, values: values(plan.paths)),
            PlanRow(label: HebrewCatalog.UI.planNetwork, values: values([plan.networkText])),
            PlanRow(label: HebrewCatalog.UI.planBudget, values: values([plan.budgetText])),
            PlanRow(label: HebrewCatalog.UI.planSteps, values: stepValues),
        ]
    }
}
