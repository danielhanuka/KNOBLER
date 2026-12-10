import AppKit
import KnoblerKit

/// Native, keyboard-accessible folder picker. Repository validation remains at the daemon's
/// `project.create` boundary; the panel is responsible only for returning a local folder URL.
@MainActor
public enum ProjectFolderPanel {
    public static func chooseProjectFolder() -> URL? {
        let panel = NSOpenPanel()
        panel.title = HebrewCatalog.UI.selectProject
        panel.message = HebrewCatalog.UI.chooseProjectFolderMessage
        panel.prompt = HebrewCatalog.UI.openProject
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.canCreateDirectories = false
        panel.resolvesAliases = true
        return panel.runModal() == .OK ? panel.url : nil
    }
}
