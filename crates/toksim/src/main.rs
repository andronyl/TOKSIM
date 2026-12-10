//! TOKSIM: research site simulator (tokamak, hadron collider, SBR-1, SRR-1, site utilities).
// On Windows the workstation is a GUI program (no console window when it is
// double-clicked); the command-line tools attach to the parent console.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if std::env::args().len() > 1 {
        // SAFETY: plain Win32 call without pointers
        #[allow(unsafe_code)]
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS);
        }
    }
    std::process::exit(toksim_app::run_cli());
}
