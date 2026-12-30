//! Set the Windows x86 executable manifest.

fn main() {
    if std::env::var("TARGET").as_deref() == Ok("i686-pc-windows-msvc") {
        // Declare the normal user execution level so Windows does not treat
        // these 32-bit update executables as legacy installer programs.
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    }
}
