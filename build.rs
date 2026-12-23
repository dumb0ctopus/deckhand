fn main() {
    // Load Windows' own libraries from System32 only, never from the folder the program sits in, which
    // for a download is one that anything else can be saved to.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    tauri_build::build()
}
