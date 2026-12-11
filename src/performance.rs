//! Opt-in measurements; ordinary launches do not collect or write samples.
use std::{path::PathBuf, time::Instant};
use std::{ptr::null, time::Duration};
use windows_sys::Win32::{Foundation::{CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0},
    System::Threading::*, UI::WindowsAndMessaging::*};

const FRAME: Duration = Duration::from_nanos(16_666_667);

/// A one-shot waitable timer shares the UI thread's input wait. It does not
/// change the system timer resolution, spin, or enqueue catch-up frames.
pub struct FrameClock {
    timer: HANDLE,
    next: Instant,
}

impl FrameClock {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let mut timer = CreateWaitableTimerExW(null(),null(),CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,TIMER_ALL_ACCESS);
            if timer.is_null() { timer = CreateWaitableTimerExW(null(),null(),0,TIMER_ALL_ACCESS); }
            if timer.is_null() { return Err(std::io::Error::last_os_error().to_string()); }
            let mut result = Self { timer, next: Instant::now() };
            result.advance()?;
            Ok(result)
        }
    }

    pub fn due(&self) -> bool { Instant::now() >= self.next }

    pub fn advance(&mut self) -> Result<(), String> {
        let now = Instant::now();
        self.next += FRAME;
        if self.next <= now { self.next = now + FRAME; }
        let ns = self.next.saturating_duration_since(Instant::now()).as_nanos();
        let due = -(((ns+99)/100).max(1) as i64);
        if unsafe { SetWaitableTimerEx(self.timer,&due,0,None,null(),null(),0) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    pub fn wait(&self) -> Result<bool, String> {
        let result = unsafe { MsgWaitForMultipleObjectsEx(1,&self.timer,INFINITE,QS_ALLINPUT,MWMO_INPUTAVAILABLE) };
        if result == WAIT_FAILED { return Err(std::io::Error::last_os_error().to_string()); }
        Ok(result == WAIT_OBJECT_0)
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        unsafe { CancelWaitableTimer(self.timer); CloseHandle(self.timer); }
    }
}

pub struct FrameProfile {
    path: PathBuf,
    last: Option<Instant>,
    intervals: Vec<f64>,
    draws: Vec<f64>,
    finished: bool,
}

impl FrameProfile {
    pub fn from_env() -> Option<Self> {
        Some(Self { path: std::env::var_os("LINGQI_PROFILE_PATH")?.into(), last: None,
            intervals: Vec::with_capacity(600), draws: Vec::with_capacity(600), finished: false })
    }

    pub fn record(&mut self, started: Instant) {
        if self.finished { return; }
        if let Some(last) = self.last { self.intervals.push(started.duration_since(last).as_secs_f64()*1000.); }
        self.last = Some(started);
        self.draws.push(started.elapsed().as_secs_f64()*1000.);
        if self.intervals.len() < 600 { return; }
        let mean = self.intervals.iter().sum::<f64>() / self.intervals.len() as f64;
        let over_25 = self.intervals.iter().filter(|&&t| t>25.).count();
        self.intervals.sort_by(f64::total_cmp);
        self.draws.sort_by(f64::total_cmp);
        let report = format!("samples={}\nfps={:.2}\ninterval_p50_ms={:.3}\ninterval_p95_ms={:.3}\ninterval_max_ms={:.3}\ninterval_over_25ms={}\ndraw_p50_ms={:.3}\ndraw_p95_ms={:.3}\ndraw_max_ms={:.3}\n",
            self.intervals.len(),1000./mean,self.intervals[300],self.intervals[570],self.intervals[599],over_25,
            self.draws[300],self.draws[570],self.draws[self.draws.len()-1]);
        let _ = std::fs::write(&self.path, report);
        self.finished = true;
        self.intervals.clear(); self.intervals.shrink_to_fit();
        self.draws.clear(); self.draws.shrink_to_fit();
    }
}
