import Foundation

/// Lists the models a local runtime has installed so the picker can offer `adapter:model`.
/// Only Ollama's own read-only tag list on loopback is asked; no credential is involved and a
/// missing or slow server simply yields no names.
public enum LocalModelDiscovery {
    @Sendable
    public static func installedModels(for adapter: String) async -> [String] {
        guard adapter == "ollama", let url = URL(string: "http://127.0.0.1:11434/api/tags") else { return [] }
        var request = URLRequest(url: url)
        request.timeoutInterval = 1.5
        guard let (data, response) = try? await URLSession.shared.data(for: request),
              (response as? HTTPURLResponse)?.statusCode == 200,
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let models = object["models"] as? [[String: Any]] else { return [] }
        return models.compactMap { $0["name"] as? String }
    }
}
