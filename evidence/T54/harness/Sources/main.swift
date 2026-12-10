import Foundation
import KnoblerMac

@main
struct T54HarnessMain {
    static func main() async {
        let report = await WorkspaceAcceptance.run()
        print(report.text)
        if !report.passed {
            Foundation.exit(1)
        }
    }
}
