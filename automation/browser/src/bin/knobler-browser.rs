fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = knobler_browser::cli(&args);
    std::process::exit(code);
}
