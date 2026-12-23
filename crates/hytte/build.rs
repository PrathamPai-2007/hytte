fn main() {
    // Icons, manifest and version info (hytte.rc). A failure here must fail the build: without
    // the manifest the pill is not DPI-aware and the CLI opens a console window on double-click.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let v = std::env::var("CARGO_PKG_VERSION").unwrap();
        let comma = format!("{},0", v.split('-').next().unwrap().replace('.', ","));
        embed_resource::compile(
            "hytte.rc",
            [
                format!("HYTTE_VER_COMMA={comma}"),
                format!("HYTTE_VER_STR=\"{v}\""),
            ],
        )
        .manifest_required()
        .unwrap();
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=hytte.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets");
    bundle_panes();
}

fn bundle_panes() {
    use std::{env, fs, path::PathBuf};
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../examples/panes");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = vec![("index.json".to_owned(), root.join("index.json"))];
    for dir in fs::read_dir(&root).unwrap().map(Result::unwrap) {
        if !dir.path().join("pane.toml").is_file() {
            continue;
        }
        for file in fs::read_dir(dir.path()).unwrap().map(Result::unwrap) {
            if file.file_type().unwrap().is_file() {
                let name = format!(
                    "{}/{}",
                    dir.file_name().to_string_lossy(),
                    file.file_name().to_string_lossy()
                );
                files.push((name, file.path()));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let entries: String = files
        .into_iter()
        .map(|(name, path)| format!("({name:?}, include_bytes!({path:?})),\n"))
        .collect();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("pane_catalog.rs");
    fs::write(out, format!("&[{entries}]")).unwrap();
}
