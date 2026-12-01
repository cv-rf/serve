fn main() {
    println!("cargo:return-if-env-changed=PKGD_CHANNEL");

    let version = env!("CARGO_PKG_VERSION");
    let full_version = match std::env::var("PKGD_CHANNEL") {
        Ok(ch) if !ch.is_empty() && ch != "stable" => format!("{version}-{ch}"),
        _ => version.to_string(),
    };

    println!("cargo:rustc-env=FULL_VERSION={full_version}")
}
