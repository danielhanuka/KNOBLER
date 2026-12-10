import ApplicationServices
import Foundation

func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var result: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &result) == .success
        ? result : nil
}

func dumpTree(_ element: AXUIElement, depth: Int) {
    guard depth <= 30 else { return }
    let names = [kAXRoleAttribute, kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute]
    let fields = names.compactMap { name -> String? in
        guard let value = attribute(element, name) as? String, !value.isEmpty else { return nil }
        return "\(name)=\(String(reflecting: value))"
    }
    print(String(repeating: "  ", count: depth) + fields.joined(separator: " "))
    let children = attribute(element, kAXChildrenAttribute) as? [AXUIElement] ?? []
    for child in children {
        dumpTree(child, depth: depth + 1)
    }
}

guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]), pid > 0 else {
    FileHandle.standardError.write(Data("Usage: swift ax-dump.swift PID\n".utf8))
    exit(2)
}
guard AXIsProcessTrusted() else {
    FileHandle.standardError.write(Data("Accessibility permission is required in the owner session.\n".utf8))
    exit(1)
}
let app = AXUIElementCreateApplication(pid)
guard let window = attribute(app, kAXFocusedWindowAttribute),
      CFGetTypeID(window) == AXUIElementGetTypeID() else {
    FileHandle.standardError.write(Data("No focused accessibility window for this PID.\n".utf8))
    exit(1)
}
dumpTree(window as! AXUIElement, depth: 0)
