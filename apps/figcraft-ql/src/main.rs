//! FigCraft's macOS Finder extensions (#4346): the Space-bar preview and the thumbnail of a
//! `.figcraft` file. Both bundles in `FigCraft.app/Contents/PlugIns` hold this executable; each
//! one's Info.plist names the class it serves. The document itself is never loaded: what is shown
//! is the picture saved in the file.

#[cfg(target_os = "macos")]
mod mac;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod picture;

fn main() -> std::process::ExitCode {
    #[cfg(target_os = "macos")]
    {
        mac::run()
    }
    #[cfg(not(target_os = "macos"))]
    {
        eprintln!("figcraft-ql is a macOS Finder extension");
        std::process::ExitCode::FAILURE
    }
}
