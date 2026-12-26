//! Writes the log to one file per day and keeps the last seven.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::SystemInformation::GetLocalTime;

const KEPT: usize = 7;

struct Logger {
    folder: PathBuf,
    /// The day the open file is for, as yyyymmdd.
    file: Mutex<Option<(String, File)>>,
}

/// Starts logging. Logging never fails the app: a folder that cannot be written only means no log.
pub fn start(folder: PathBuf) {
    if log::set_boxed_logger(Box::new(Logger { folder, file: Mutex::new(None) })).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
        let message = info.payload_as_str().unwrap_or("no message");
        log::error!(target: "salter_app::fatal", "Unhandled panic{place}: {message}");
    }));
    unsafe { SetUnhandledExceptionFilter(Some(crashed)) };
}

/// Notes a crash in native code before Windows ends the process.
unsafe extern "system" fn crashed(info: *const EXCEPTION_POINTERS) -> i32 {
    if let Some(record) = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) } {
        log::error!(
            target: "salter_app::fatal",
            "Unhandled exception 0x{:08X} at {:p}",
            record.ExceptionCode.0,
            record.ExceptionAddress
        );
    }
    0 // EXCEPTION_CONTINUE_SEARCH
}

impl Logger {
    fn write(&self, now: SYSTEMTIME, level: &str, message: &str) -> std::io::Result<()> {
        let day = format!("{:04}{:02}{:02}", now.wYear, now.wMonth, now.wDay);
        let mut guard = self.file.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().is_none_or(|(open, _)| *open != day) {
            fs::create_dir_all(&self.folder)?;
            let path = self.folder.join(format!("salter-{day}.log"));
            *guard = Some((day, OpenOptions::new().create(true).append(true).open(path)?));
            self.clean();
        }
        let Some((_, file)) = guard.as_mut() else { return Ok(()) };
        let (y, mo, d) = (now.wYear, now.wMonth, now.wDay);
        let (h, mi, s, ms) = (now.wHour, now.wMinute, now.wSecond, now.wMilliseconds);
        // One call per line, so lines of two processes never mix.
        file.write_all(
            format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}.{ms:03} [{level}] {message}\r\n").as_bytes(),
        )
    }

    fn clean(&self) {
        let Ok(entries) = fs::read_dir(&self.folder) else { return };
        let is_log = |name: &str| name.starts_with("salter-") && name.ends_with(".log");
        let mut logs: Vec<PathBuf> =
            entries.flatten().filter(|e| e.file_name().to_str().is_some_and(is_log)).map(|e| e.path()).collect();
        // The names sort by date.
        logs.sort();
        for old in logs.iter().rev().skip(KEPT) {
            let _ = fs::remove_file(old);
        }
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // Libraries only when something is wrong.
        metadata.level() <= Level::Warn || metadata.target().starts_with("salter")
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            let level = match record.level() {
                Level::Error if record.target().ends_with("::fatal") => "FTL",
                Level::Error => "ERR",
                Level::Warn => "WRN",
                _ => "INF",
            };
            let _ = self.write(unsafe { GetLocalTime() }, level, &record.args().to_string());
        }
    }

    fn flush(&self) {}
}
