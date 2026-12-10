import Foundation
import KnoblerKit
import KnoblerMac

@main
struct T58HarnessMain {
    static func main() async {
        let specs = await MainActor.run { SpecsAcceptance.run() }
        let voice = await VoiceAcceptance.run()

        print(specs.text)
        print("")
        print(voice.text)
        print("")

        let allPassed = specs.passed && voice.passed
        print(allPassed ? "T58 harness RESULT pass" : "T58 harness RESULT fail")
        if !allPassed {
            Foundation.exit(1)
        }
    }
}
