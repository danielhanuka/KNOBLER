@main
struct BidiProbe {
    static func main() {
        for (line, expected) in [
            ("המודל ollama:qwen2.5-coder:7b סיים", "ollama:qwen2.5-coder:7b"),
            ("הריצו git diff --check עכשיו", "git diff --check"),
            ("הריצו git show HEAD~ עכשיו", "git show HEAD~"),
            ("הריצו git show HEAD^ עכשיו", "git show HEAD^"),
            ("פתחו /tmp/my-file- עכשיו", "/tmp/my-file-"),
            ("המזהה 0123456789012345678901234567890123456789 נשמר", "0123456789012345678901234567890123456789"),
            ("פתחו /tmp/קובץ חדש.txt עכשיו", "/tmp/קובץ חדש.txt")
        ] {
            let bytes = Array(line.utf8)
            let actual = HebrewBidi.detectIsolationRanges(in: line).map {
                String(decoding: bytes[$0.start_utf8..<$0.end_utf8], as: UTF8.self)
            }
            print("\(actual == [expected] ? "PASS" : "FAIL") expected \(String(reflecting: expected)), isolated \(actual)")
        }
    }
}
