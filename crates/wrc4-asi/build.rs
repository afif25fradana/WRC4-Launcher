fn main() {
    println!("cargo::rerun-if-changed=version.def");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86")
        && let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR")
    {
        println!("cargo::rustc-link-arg-cdylib=/DEF:{manifest_dir}\\version.def");
    }
}
