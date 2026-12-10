import Foundation
import KnoblerMac

@main
struct T37HarnessMain {
    static func main() async {
        let report = await NotifyAcceptance.run()
        print(report.text)
        if !report.passed {
            Foundation.exit(1)
        }
    }
}
