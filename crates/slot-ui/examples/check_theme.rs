//! Checks theme files: cargo run -p slot-ui --example check_theme -- my-theme.toml
use std::path::Path;

fn main() {
    let mut failed = false;
    for arg in std::env::args().skip(1) {
        let path = Path::new(&arg);
        let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("theme");
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                println!("{arg}: {error}");
                failed = true;
                continue;
            }
        };
        match slot_ui::themes::parse(id, &text) {
            Ok(theme) => println!("{arg}: {} is complete", theme.name),
            Err(problems) => {
                failed = true;
                println!("{arg}:");
                for problem in problems {
                    println!("  {problem}");
                }
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
