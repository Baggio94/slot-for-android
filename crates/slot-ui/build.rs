//! Every file in themes/ is a theme of the app: this lists them for
//! src/themes.rs, so adding a theme is adding its file.
use std::{env, fs, path::Path};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("themes");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = fs::read_dir(&dir)
        .expect("crates/slot-ui/themes")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    files.sort();
    let mut out = String::from("/// The themes in crates/slot-ui/themes/: (id, file).\n");
    out += "pub(crate) const BUILT_IN: &[(&str, &str)] = &[\n";
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("a theme's file name");
        out += &format!(
            "    ({id:?}, include_str!({:?})),\n",
            path.display().to_string()
        );
    }
    out += "];\n";
    fs::write(
        Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("themes.rs"),
        out,
    )
    .expect("write themes.rs");
}
