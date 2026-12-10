import Foundation
import KnoblerMac

@main
struct T30HarnessMain {
    static func main() async {
        let report = await ServiceAcceptance.run()
        print(report.text)
        if !report.passed {
            Foundation.exit(1)
        }
    }
}
