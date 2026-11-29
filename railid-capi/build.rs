use std::env;

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    match target_os.as_str() {
        "linux" => {
            println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,librailid.so.3");
        }
        "macos" => {
            println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/librailid.3.dylib");
            println!("cargo:rustc-cdylib-link-arg=-Wl,-compatibility_version,3.0.0");
            println!("cargo:rustc-cdylib-link-arg=-Wl,-current_version,3.0.0");
        }
        _ => {}
    }
}
