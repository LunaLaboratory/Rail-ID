use std::env;

/// Apple expects up to three numeric components. Cargo versions may carry a
/// pre-release/build suffix (`4.2.2-rc.1`); only the numeric core is valid in
/// `LC_ID_DYLIB`.
fn macos_version(value: &str) -> String {
    let core = value.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<&str> = core.split('.').collect();
    let valid = (1..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
    assert!(
        valid,
        "CARGO_PKG_VERSION {value:?} is not a numeric dotted version"
    );
    core.to_owned()
}

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    match target_os.as_str() {
        "linux" => {
            println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,librailid.so");
        }
        "macos" => {
            let current = macos_version(&env::var("CARGO_PKG_VERSION").unwrap_or_default());
            println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/librailid.dylib");
            // ABI 4: the compatibility version is the oldest ABI this dylib
            // supports; the current version tracks the crate release.
            println!("cargo:rustc-cdylib-link-arg=-Wl,-compatibility_version,4.0.0");
            println!("cargo:rustc-cdylib-link-arg=-Wl,-current_version,{current}");
        }
        _ => {}
    }
}
