import Testing

@main
struct PreviewTestRunner {
    static func main() async {
        await Testing.__swiftPMEntryPoint() as Never
    }
}
