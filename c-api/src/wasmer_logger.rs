use chrono::Local;
use log::trace;
use log::{Level, LevelFilter, Metadata, Record};

struct WasmerLogger;

use std::sync::Once;

static INIT: Once = Once::new();

impl log::Log for WasmerLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Trace
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            println!(
                "{:<5}[{}] [{}]\t{}",
                record.level(),
                Local::now().format("%Y-%m-%d %H:%M:%S:%3f"),
                record
                    .file()
                    .unwrap()
                    .rsplit_terminator('/')
                    .next()
                    .unwrap(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

pub fn init(log_level: LevelFilter) {
    INIT.call_once(|| {
        log::set_boxed_logger(Box::new(WasmerLogger))
            .map(|()| {
                log::set_max_level(log_level);
                trace!("Initializing WasmerLogger with {log_level} ...");
            })
            .unwrap();
    });
}

pub fn set_log_level(log_level: LevelFilter) {
    // Extra safety to check that logger is truly initialized
    if !INIT.is_completed() {
        init(log_level);
    }

    log::set_max_level(log_level);
    trace!("Setting log level to {log_level} ...");
}

pub fn u64_to_log_level(value: u64) -> Result<LevelFilter, &'static str> {
    match value {
        0 => Ok(LevelFilter::Off),
        1 => Ok(LevelFilter::Error),
        2 => Ok(LevelFilter::Warn),
        3 => Ok(LevelFilter::Info),
        4 => Ok(LevelFilter::Debug),
        5 => Ok(LevelFilter::Trace),
        _ => Err("Undefined log level"),
    }
}

#[cfg(test)]
pub mod test {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    /// `log::max_level` is process-global and tests run in parallel threads,
    /// so every test that reads or writes it must hold this lock.
    static LOG_LEVEL_LOCK: Mutex<()> = Mutex::new(());

    /// Acquires the lock (ignoring poisoning from a previously failed test)
    /// and starts the test from a known `Off` state.
    fn lock_log_level() -> MutexGuard<'static, ()> {
        let guard = LOG_LEVEL_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        reset_log_level_to_off();
        guard
    }

    // Helper method used only for tests to reset the log level to Off
    // This way, we make surre it doesn't interfere with the other tests
    fn reset_log_level_to_off() {
        log::set_max_level(LevelFilter::Off);
    }

    #[test]
    fn test_init_only_once() {
        let _lock = lock_log_level();
        init(LevelFilter::Off);
        init(LevelFilter::Error);
        init(LevelFilter::Warn);
        init(LevelFilter::Info);
        init(LevelFilter::Debug);
        init(LevelFilter::Trace);
        assert_eq!(log::max_level(), LevelFilter::Off);
    }

    #[test]
    fn test_set_log_level() {
        let _lock = lock_log_level();
        init(LevelFilter::Off);
        assert_eq!(log::max_level(), LevelFilter::Off);

        set_log_level(LevelFilter::Error);
        assert_eq!(log::max_level(), LevelFilter::Error);

        reset_log_level_to_off();
    }

    #[test]
    fn test_set_log_level_with_uninitialized_logger() {
        let _lock = lock_log_level();
        set_log_level(LevelFilter::Warn);
        assert_eq!(log::max_level(), LevelFilter::Warn);

        reset_log_level_to_off();
    }

    #[test]
    fn test_u64_to_log_level() {
        let result = u64_to_log_level(0);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), LevelFilter::Off);

        let result = u64_to_log_level(1);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), LevelFilter::Error);

        let result = u64_to_log_level(2);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), LevelFilter::Warn);

        let result = u64_to_log_level(3);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), LevelFilter::Info);

        let result = u64_to_log_level(4);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), LevelFilter::Debug);

        let result = u64_to_log_level(5);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), LevelFilter::Trace);

        let result = u64_to_log_level(6);
        assert!(result.is_err());
    }
}
