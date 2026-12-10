import Foundation
import KnoblerKit

/// One `plan.revise` command. Events come back through the app's own subscription
/// (`ManagerController`), so this connection only sends and closes.
public enum SpecDaemonClient {
    public static func revise(
        endpoint: KCPEndpoint,
        projectId: ProjectId,
        expectedRev: Revision,
        changes: JSONObject
    ) async throws {
        let client = try KCPClient(endpoint: endpoint)
        try await client.connect()
        do {
            _ = try await client.sendCommand(
                method: "plan.revise",
                projectId: projectId,
                expectedRev: expectedRev,
                changes: changes
            )
        } catch {
            await client.disconnect()
            throw error
        }
        await client.disconnect()
    }
}
