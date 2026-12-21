//! Background `CameraStream` thread controller (dispatching V4L2, MIPI SoftISP, and VM Bridge)
//! and headless single-frame capture helper.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::capture::run_capture_session;
use super::types::{LiveFrame, Resolution};

pub struct CameraStream {
    stop: Arc<AtomicBool>,
    pub mirror: Arc<AtomicBool>,
    pub latest_frame: Arc<Mutex<Option<LiveFrame>>>,
    pub active_format: Arc<Mutex<Option<String>>>,
    pub error_msg: Arc<Mutex<Option<String>>>,
    handle: Option<JoinHandle<()>>,
}

impl CameraStream {
    pub fn start(
        device_path: String,
        res: Resolution,
        preferred_pixfmt: Option<u32>,
        mirror_initial: bool,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let mirror = Arc::new(AtomicBool::new(mirror_initial));
        let latest_frame = Arc::new(Mutex::new(None));
        let active_format = Arc::new(Mutex::new(None));
        let error_msg = Arc::new(Mutex::new(None));

        let stop_t = Arc::clone(&stop);
        let mirror_t = Arc::clone(&mirror);
        let frame_t = Arc::clone(&latest_frame);
        let fmt_t = Arc::clone(&active_format);
        let err_t = Arc::clone(&error_msg);

        let handle = thread::spawn(move || {
            let res_run = if crate::vm_bridge::is_vm_device_path(&device_path) {
                crate::vm_bridge::run_vm_capture_session(
                    &device_path,
                    res,
                    &stop_t,
                    &mirror_t,
                    &frame_t,
                    &fmt_t,
                )
            } else if crate::mipi::is_mipi_device_path(&device_path) {
                crate::mipi::run_mipi_capture_session(
                    &device_path,
                    res,
                    preferred_pixfmt,
                    &stop_t,
                    &mirror_t,
                    &frame_t,
                    &fmt_t,
                )
            } else {
                run_capture_session(
                    &device_path,
                    res,
                    preferred_pixfmt,
                    &stop_t,
                    &mirror_t,
                    &frame_t,
                    &fmt_t,
                )
            };
            if let Err(msg) = res_run {
                if let Ok(mut e) = err_t.lock() {
                    *e = Some(msg);
                }
            }
        });

        Self {
            stop,
            mirror,
            latest_frame,
            active_format,
            error_msg,
            handle: Some(handle),
        }
    }

    pub fn stop_and_join(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for CameraStream {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

/// Captures a single RGB24 frame headlessly (used by `bes-camera --capture`),
/// waiting briefly for sensor auto-exposure / auto-white-balance to settle.
pub fn capture_single_frame(
    device_path: &str,
    res: Resolution,
    preferred_pixfmt: Option<u32>,
    timeout_ms: u64,
) -> Result<LiveFrame, String> {
    let mut stream = CameraStream::start(device_path.to_string(), res, preferred_pixfmt, false);
    let start = Instant::now();
    let mut best_frame: Option<LiveFrame> = None;

    while start.elapsed() < Duration::from_millis(timeout_ms) {
        if let Some(msg) = stream.error_msg.lock().ok().and_then(|g| g.clone()) {
            stream.stop_and_join();
            return Err(msg);
        }
        if let Some(frame) = stream.latest_frame.lock().ok().and_then(|g| g.clone()) {
            let settled = frame.seq >= 6 || start.elapsed() >= Duration::from_millis(500);
            best_frame = Some(frame);
            if settled {
                stream.stop_and_join();
                return Ok(best_frame.unwrap());
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
    stream.stop_and_join();
    best_frame.ok_or_else(|| "Timed out waiting for camera frame".to_string())
}
