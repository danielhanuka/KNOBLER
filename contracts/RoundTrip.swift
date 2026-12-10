import Foundation

@main
struct RoundTrip {
    struct Entry: Decodable {
        let type: String
        let value: JSONValue
    }

    static func check<T: Codable>(_ type: T.Type, _ value: JSONValue) throws {
        let decoder = JSONDecoder()
        let encoder = JSONEncoder()
        let decoded = try decoder.decode(type, from: encoder.encode(value))
        let roundTrip = try decoder.decode(JSONValue.self, from: encoder.encode(decoded))
        guard roundTrip == value else {
            throw TestFailure.roundTrip(String(describing: type))
        }
    }

    enum TestFailure: Error {
        case fixtureType(String)
        case roundTrip(String)
    }

    static func main() throws {
        let fixtures = URL(fileURLWithPath: CommandLine.arguments[1])
        let entries = try JSONDecoder().decode([Entry].self, from: Data(contentsOf: fixtures))
        for entry in entries {
            switch entry.type {
            case "Command": try check(Command.self, entry.value)
            case "Event": try check(Event.self, entry.value)
            case "SuccessResponse": try check(SuccessResponse.self, entry.value)
            case "ErrorResponse": try check(ErrorResponse.self, entry.value)
            case "ProviderCapabilities": try check(ProviderCapabilities.self, entry.value)
            case "ProviderAdapter": try check(ProviderAdapter.self, entry.value)
            case "ProviderEvent": try check(ProviderEvent.self, entry.value)
            case "SandboxProvider": try check(SandboxProvider.self, entry.value)
            case "PolicyDecision": try check(PolicyDecision.self, entry.value)
            case "Gate": try check(Gate.self, entry.value)
            case "GateResult": try check(GateResult.self, entry.value)
            default: throw TestFailure.fixtureType(entry.type)
            }
        }
        print("Swift round-tripped \(entries.count) golden fixtures")
    }
}
