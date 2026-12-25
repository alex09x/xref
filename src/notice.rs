/*
 * XRef — a line on stderr for work that takes longer than a moment (#439)
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! Two silent minutes look like a hang. A `Notice` prints its line once the work it covers has
//! run for a second, and nothing when the work ends sooner.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

/// How long the work may stay silent.
const SILENT: Duration = Duration::from_secs(1);

/// The line is held until `SILENT` has passed; dropping the notice ends the wait.
pub struct Notice {
    done: Option<Sender<()>>,
    waiter: Option<JoinHandle<()>>,
}

impl Notice {
    /// Print `xref: LINE` to stderr unless this is dropped within a second.
    #[must_use]
    pub fn after_a_second(line: String) -> Self {
        Self::new(SILENT, move || eprintln!("xref: {line}"))
    }

    fn new(silent: Duration, say: impl FnOnce() + Send + 'static) -> Self {
        let (done, wait) = channel();
        let waiter = std::thread::spawn(move || {
            if wait.recv_timeout(silent) == Err(RecvTimeoutError::Timeout) {
                say();
            }
        });
        Self { done: Some(done), waiter: Some(waiter) }
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        drop(self.done.take());
        if let Some(waiter) = self.waiter.take() {
            let _ = waiter.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Notice;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn only_work_past_the_silent_time_is_announced() {
        let (said, heard) = channel();
        let quick = said.clone();
        drop(Notice::new(Duration::from_secs(3600), move || quick.send("quick").unwrap_or_default()));
        let slow = Notice::new(Duration::ZERO, move || said.send("slow").unwrap_or_default());
        assert_eq!(heard.recv_timeout(Duration::from_secs(60)), Ok("slow"));
        drop(slow);
        assert!(heard.try_recv().is_err());
    }
}
