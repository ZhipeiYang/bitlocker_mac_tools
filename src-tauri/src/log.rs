// Structured logging: timestamp level file:line message

use std::time::SystemTime;

pub(crate) fn now() -> String {
    let d = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = d.as_secs();
    let ms = d.subsec_nanos() / 1_000_000;
    let h = (total_secs / 3600) % 24;
    let m = (total_secs / 60) % 60;
    let s = total_secs % 60;
    format!("{:02}:{:02}:{:02}.{:03}", h, m, s, ms)
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        eprintln!("{} [INFO  {}:{}] {}",
            $crate::log::now(), file!(), line!(), format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => {
        eprintln!("{} [ERROR {}:{}] {}",
            $crate::log::now(), file!(), line!(), format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {
        eprintln!("{} [WARN  {}:{}] {}",
            $crate::log::now(), file!(), line!(), format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        eprintln!("{} [DEBUG {}:{}] {}",
            $crate::log::now(), file!(), line!(), format_args!($($arg)*))
    };
}
