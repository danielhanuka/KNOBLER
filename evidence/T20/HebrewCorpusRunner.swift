import Testing

@main
struct HebrewCorpusRunner {
    static func main() async {
        await Testing.__swiftPMEntryPoint() as Never
    }
}
