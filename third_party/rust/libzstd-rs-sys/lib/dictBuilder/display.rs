use std::fmt;
use std::io::{self, Write};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum DisplayLevel {
    #[default]
    None = 0,
    Error = 1,
    Progress = 2,
    Details = 3,
    Debug = 4,
}

impl From<u32> for DisplayLevel {
    fn from(level: u32) -> Self {
        match level {
            0 => Self::None,
            1 => Self::Error,
            2 => Self::Progress,
            3 => Self::Details,
            _ => Self::Debug,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Display {
    level: DisplayLevel,
}

impl Display {
    pub(super) fn new(level: DisplayLevel) -> Self {
        Self { level }
    }

    pub(super) fn enabled(self, level: DisplayLevel) -> bool {
        self.level >= level
    }

    fn log(self, level: DisplayLevel, args: fmt::Arguments<'_>, newline: bool) {
        if self.enabled(level) {
            let mut stderr = io::stderr().lock();
            if newline {
                let _ = writeln!(stderr, "{args}");
            } else {
                let _ = stderr.write_fmt(args);
            }
            let _ = stderr.flush();
        }
    }

    pub(super) fn error(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Error, args, true);
    }

    pub(super) fn progress(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Progress, args, true);
    }

    pub(super) fn details(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Details, args, true);
    }

    pub(super) fn debug(self, args: fmt::Arguments<'_>) {
        self.log(DisplayLevel::Debug, args, true);
    }

    pub(super) fn lower(self) -> Self {
        Self::new(match self.level {
            DisplayLevel::None | DisplayLevel::Error => DisplayLevel::None,
            DisplayLevel::Progress => DisplayLevel::Error,
            DisplayLevel::Details => DisplayLevel::Progress,
            DisplayLevel::Debug => DisplayLevel::Details,
        })
    }

    pub(super) fn notification_level(self) -> u32 {
        self.level as u32
    }

    /// Overwrites the progress line with spaces and returns the cursor to its start
    pub(super) fn clear_progress(self) {
        self.log(
            DisplayLevel::Progress,
            format_args!("\r{:79 }\r", ""),
            false,
        );
    }

    pub(super) fn periodic_progress(self, last_update: &mut Instant, args: fmt::Arguments<'_>) {
        const REFRESH_RATE: Duration = Duration::from_millis(150);

        if self.enabled(DisplayLevel::Progress)
            && (last_update.elapsed() > REFRESH_RATE || self.enabled(DisplayLevel::Debug))
        {
            *last_update = Instant::now();
            self.log(DisplayLevel::Progress, args, false);
        }
    }
}
