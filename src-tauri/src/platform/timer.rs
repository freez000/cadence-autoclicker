use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};

/// RAII guard enabling 1 ms Windows timer resolution only while an active engine runs.
pub struct Win32TimerGuard {
    active: bool,
}

impl Win32TimerGuard {
    pub fn acquire() -> Self {
        let rc = unsafe { timeBeginPeriod(1) };
        Self { active: rc == 0 }
    }
}

impl Drop for Win32TimerGuard {
    fn drop(&mut self) {
        if self.active {
            unsafe {
                let _ = timeEndPeriod(1);
            }
        }
    }
}
