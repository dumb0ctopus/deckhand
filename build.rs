fn main() {
    // Load Windows' own libraries from System32 only, never from the folder the program sits in, which
    // for a download is one that anything else can be saved to.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // The speech library is only there once someone has downloaded it, so it is loaded when it is needed.
    println!("cargo:rustc-link-arg=/DELAYLOAD:sherpa-onnx-c-api.dll");
    println!("cargo:rustc-link-arg=delayimp.lib");
    tauri_build::build()
}
