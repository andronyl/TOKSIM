//! Running the dedicated server as a Windows service.
//!
//! `toksim service install` registers a service "TOKSIM" that starts
//! `toksim.exe service run` (with `--config` if one was given) automatically
//! at boot; `toksim service uninstall` removes it. The service manager's stop
//! request saves the site and stops the server like Ctrl+C does. Logs go to
//! the log files in the data directory.
use crate::cli::ServiceCmd;

/// Service name in the Windows service manager.
pub const NAME: &str = "TOKSIM";

#[cfg(not(windows))]
/// `toksim service ...` outside Windows: explains the alternatives.
pub fn command(_what: &ServiceCmd, _config: Option<&std::path::Path>) -> i32 {
    eprintln!("toksim: Windows services exist only on Windows; on Linux use packaging/systemd/toksim.service, or the container image");
    2
}

#[cfg(windows)]
/// `toksim service install | uninstall | run`.
pub fn command(what: &ServiceCmd, config: Option<&std::path::Path>) -> i32 {
    let r = match what {
        ServiceCmd::Install => win::install(config),
        ServiceCmd::Uninstall => win::uninstall(),
        ServiceCmd::Run => win::run(config),
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("toksim: {e}");
            tracing::error!(error = %e, "service");
            1
        }
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;

    use windows_service::service::{
        ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode, ServiceInfo, ServiceStartType, ServiceState, ServiceStatus,
        ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::service_dispatcher;
    use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

    use super::NAME;

    static CONFIG: OnceLock<Option<PathBuf>> = OnceLock::new();

    pub fn install(config: Option<&Path>) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut args = vec![OsString::from("service"), OsString::from("run")];
        if let Some(c) = config {
            let c = std::fs::canonicalize(c).map_err(|e| format!("{}: {e}", c.display()))?;
            args.insert(0, c.into_os_string());
            args.insert(0, OsString::from("--config"));
        }
        let m =
            ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE).map_err(|e| e.to_string())?;
        let info = ServiceInfo {
            name: OsString::from(NAME),
            display_name: OsString::from("TOKSIM site server"),
            service_type: ServiceType::OWN_PROCESS,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: args,
            dependencies: vec![],
            account_name: None,
            account_password: None,
        };
        let svc = m.create_service(&info, ServiceAccess::CHANGE_CONFIG).map_err(|e| e.to_string())?;
        let _ = svc.set_description("Runs a TOKSIM research site headless and serves it to workstations.");
        println!("service {NAME} installed; start it with: sc start {NAME}");
        Ok(())
    }

    pub fn uninstall() -> Result<(), String> {
        let m = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).map_err(|e| e.to_string())?;
        let svc = m.open_service(NAME, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE).map_err(|e| e.to_string())?;
        if svc.query_status().map_err(|e| e.to_string())?.current_state != ServiceState::Stopped {
            let _ = svc.stop();
            std::thread::sleep(Duration::from_secs(2));
        }
        svc.delete().map_err(|e| e.to_string())?;
        println!("service {NAME} removed");
        Ok(())
    }

    windows_service::define_windows_service!(ffi_main, service_main);

    pub fn run(config: Option<&Path>) -> Result<(), String> {
        let _ = CONFIG.set(config.map(Path::to_path_buf));
        service_dispatcher::start(NAME, ffi_main).map_err(|e| e.to_string())
    }

    fn service_main(_args: Vec<OsString>) {
        let quit = Arc::new(AtomicBool::new(false));
        let q = quit.clone();
        let handler = move |c| match c {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                q.store(true, Ordering::Relaxed);
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        };
        let Ok(h) = service_control_handler::register(NAME, handler) else { return };
        let status = |state, code| ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
            } else {
                ServiceControlAccept::empty()
            },
            exit_code: ServiceExitCode::Win32(code),
            checkpoint: 0,
            wait_hint: Duration::from_secs(20),
            process_id: None,
        };
        let _ = h.set_service_status(status(ServiceState::Running, 0));
        let cfg = crate::appconfig::AppConfig::load(CONFIG.get().and_then(Option::as_deref));
        let code = match cfg {
            Ok(cfg) => crate::service::run(&cfg, false, &quit),
            Err(e) => {
                tracing::error!(error = %e, "configuration");
                2
            }
        };
        let _ = h.set_service_status(status(ServiceState::Stopped, u32::try_from(code).unwrap_or(1)));
    }
}
