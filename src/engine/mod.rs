//! The local engines are native programs that Notula starts itself. Nothing leaves the PC.

pub mod notes;
pub mod pipeline;
pub mod setup;
pub mod speakers;
pub mod speech;

use std::io::Read;
use std::net::TcpListener;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Where engines and models live. `NOTULA_MODEL_DIR` overrides it.
pub fn root() -> PathBuf {
    if let Some(dir) = std::env::var_os("NOTULA_MODEL_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(base).join("Notula").join("models")
}

pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null());
    command
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// Puts a child in a job that Windows closes with Notula, so no engine is left running.
pub fn tie_to_app(child: &Child) {
    use windows_sys::Win32::System::JobObjects::*;
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of_val(&info) as u32,
        );
        job as usize
    });
    unsafe {
        AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
    }
}

pub fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(2, 12))
        .unwrap_or(4)
}

pub fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .proxy(None)
        .max_redirects(0)
        .build()
        .into()
}

/// A local HTTP engine (whisper.cpp or llama.cpp) that is stopped when dropped.
pub struct Server {
    child: Child,
    pub port: u16,
}

impl Server {
    /// `dir` becomes the working directory, so model arguments can be plain file names
    /// and paths with non-ASCII characters never reach the C++ argument parser.
    pub fn start(
        program: &Path,
        dir: &Path,
        args: &[&str],
        name: &str,
    ) -> Result<Self, String> {
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        let log_path = std::env::temp_dir().join(format!("notula-{name}-{port}.log"));
        let log = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
        let child = command(program)
            .current_dir(dir)
            .args(args)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .stdout(log.try_clone().map_err(|e| e.to_string())?)
            .stderr(log)
            .spawn()
            .map_err(|e| format!("{name} start niet: {e}"))?;
        tie_to_app(&child);
        let mut server = Server { child, port };
        let health = agent(Duration::from_secs(3));
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let ok = health
                .get(format!("http://127.0.0.1:{port}/health"))
                .call()
                .is_ok();
            if ok {
                return Ok(server);
            }
            let stopped = server.child.try_wait().ok().flatten().is_some();
            if stopped || Instant::now() > deadline {
                let mut text = String::new();
                if let Ok(mut f) = std::fs::File::open(&log_path) {
                    let mut bytes = Vec::new();
                    let _ = f.read_to_end(&mut bytes);
                    text = String::from_utf8_lossy(&bytes).into_owned();
                }
                let last = text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("geen melding");
                return Err(format!("{name} start niet: {last}"));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
