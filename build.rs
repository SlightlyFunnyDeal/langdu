//! The Windows executables' icon and name: Windows names an application by
//! its `FileDescription`, which winresource would fill with the package name.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // `i18n!` reads these as it expands and tells cargo of none of them.
    println!("cargo:rerun-if-changed=assets/locales");
    // `cfg(windows)` is the host's, so the target is asked too: a build for
    // another system embeds nothing.
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "LangDu")
            .set("FileDescription", "LangDu")
            .compile()
            .expect("the icon compiles into the executables' resources");
    }
}
