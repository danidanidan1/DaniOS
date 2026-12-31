fn main() {
    println!("cargo:rerun-if-changed=src/app.o");
    let o = format!("{}/src/app.o", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    if std::path::Path::new(&o).exists() { println!("cargo:rustc-link-arg-bins={o}"); }
}
