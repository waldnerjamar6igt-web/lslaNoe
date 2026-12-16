use lslaNoe::lslaNoeApplication::lslaNoeApplication;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = lslaNoeApplication::run(&args);
    if code != 0 {
        std::process::exit(code);
    }
}
