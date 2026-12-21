//! Closed-loop sensor Auto-Exposure (AE) & Auto-Gain (AGC) controller with manual-slider override tracking.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use crate::v4l2::{
    ioctl, RawFdGuard, V4l2Control, V4l2QueryCtrl, VIDIOC_QUERYCTRL, VIDIOC_S_CTRL,
};

use super::abi::{V4L2_CID_ANALOGUE_GAIN, V4L2_CID_EXPOSURE};

// Track which sensor controls have been manually adjusted by the user so Auto-Exposure
// never fights manual Exposure / Gain sliders.
static MANUAL_OVERRIDE_MAP: OnceLock<Mutex<HashMap<String, HashSet<u32>>>> = OnceLock::new();

fn manual_overrides() -> &'static Mutex<HashMap<String, HashSet<u32>>> {
    MANUAL_OVERRIDE_MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn is_control_manually_overridden(sensor_subdev: &str, cid: u32) -> bool {
    manual_overrides()
        .lock()
        .ok()
        .and_then(|m| m.get(sensor_subdev).map(|s| s.contains(&cid)))
        .unwrap_or(false)
}

pub(crate) fn mark_control_manual(sensor_subdev: &str, cid: u32) {
    if let Ok(mut m) = manual_overrides().lock() {
        m.entry(sensor_subdev.to_string()).or_default().insert(cid);
    }
}

pub(crate) fn clear_manual_overrides(sensor_subdev: &str) {
    if let Ok(mut m) = manual_overrides().lock() {
        m.remove(sensor_subdev);
    }
}

#[derive(Debug, Clone)]
pub struct SensorAeState {
    pub sensor_subdev: String,
    pub exp_min: i32,
    pub exp_max: i32,
    pub exp_cur: i32,
    pub has_exp: bool,
    pub gain_min: i32,
    pub gain_max: i32,
    pub gain_cur: i32,
    pub has_gain: bool,
}

impl SensorAeState {
    pub(crate) fn probe_and_init(sensor_subdev: &str) -> Self {
        let mut st = Self {
            sensor_subdev: sensor_subdev.to_string(),
            exp_min: 1,
            exp_max: 800,
            exp_cur: 400,
            has_exp: false,
            gain_min: 16,
            gain_max: 248,
            gain_cur: 48,
            has_gain: false,
        };
        unsafe {
            let Some(guard) = RawFdGuard::open_rw(sensor_subdev, false) else {
                return st;
            };
            let mut qc_e = V4l2QueryCtrl {
                id: V4L2_CID_EXPOSURE,
                ..Default::default()
            };
            if ioctl(guard.0, VIDIOC_QUERYCTRL, &mut qc_e) == 0 && qc_e.maximum > qc_e.minimum {
                st.has_exp = true;
                st.exp_min = qc_e.minimum;
                st.exp_max = qc_e.maximum;
                // Initialize to comfortable indoor ~55% exposure so frame 1 is immediately visible
                st.exp_cur = st.exp_min + ((st.exp_max - st.exp_min) as i64 * 55 / 100) as i32;
                let mut c = V4l2Control {
                    id: V4L2_CID_EXPOSURE,
                    value: st.exp_cur,
                };
                let _ = ioctl(guard.0, VIDIOC_S_CTRL, &mut c);
            }
            let mut qc_g = V4l2QueryCtrl {
                id: V4L2_CID_ANALOGUE_GAIN,
                ..Default::default()
            };
            if ioctl(guard.0, VIDIOC_QUERYCTRL, &mut qc_g) == 0 && qc_g.maximum > qc_g.minimum {
                st.has_gain = true;
                st.gain_min = qc_g.minimum;
                st.gain_max = qc_g.maximum;
                // Most MIPI sensors (e.g. OV01A10: [256..16383]) encode gain_min as 1.0x unity;
                // start at gentle ~2.0x gain so indoor scenes are bright without high-ISO noise.
                let two_x = st.gain_min.saturating_mul(2).max(st.gain_min + 1);
                st.gain_cur = two_x.clamp(st.gain_min, st.gain_max);
                let mut c = V4l2Control {
                    id: V4L2_CID_ANALOGUE_GAIN,
                    value: st.gain_cur,
                };
                let _ = ioctl(guard.0, VIDIOC_S_CTRL, &mut c);
            }
        }
        st
    }

    /// Pure proportional AE/AGC update step (target linear luma ~ 0.34 -> ~150/255 sRGB).
    pub fn compute_next_step(&mut self, mean_luma: f32) -> (Option<i32>, Option<i32>) {
        const TARGET: f32 = 0.34;
        const DEADBAND: f32 = 0.045;
        if (mean_luma - TARGET).abs() <= DEADBAND {
            return (None, None);
        }

        let ratio = (TARGET / mean_luma.max(0.015)).clamp(0.55, 1.85);
        // Damped step (42% toward target per update to prevent hunting)
        let damped = 1.0 + (ratio - 1.0) * 0.42;

        let mut new_exp = None;
        let mut new_gain = None;

        if self.has_exp {
            let next_e = ((self.exp_cur.max(1) as f32) * damped)
                .round()
                .clamp(self.exp_min as f32, self.exp_max as f32) as i32;
            if next_e != self.exp_cur {
                self.exp_cur = next_e;
                new_exp = Some(next_e);
            }
        }

        // Use analogue gain when exposure is saturated at high or low ends
        let need_more_light =
            mean_luma < TARGET - DEADBAND && (!self.has_exp || self.exp_cur >= self.exp_max - 2);
        let need_less_light =
            mean_luma > TARGET + DEADBAND && self.has_gain && self.gain_cur > self.gain_min;
        if self.has_gain && (need_more_light || need_less_light) {
            let next_g = ((self.gain_cur.max(1) as f32) * damped)
                .round()
                .clamp(self.gain_min as f32, self.gain_max as f32) as i32;
            if next_g != self.gain_cur {
                self.gain_cur = next_g;
                new_gain = Some(next_g);
            }
        }

        (new_exp, new_gain)
    }

    pub(crate) fn apply_feedback(&mut self, mean_luma: f32) {
        let (exp_opt, gain_opt) = self.compute_next_step(mean_luma);
        if exp_opt.is_none() && gain_opt.is_none() {
            return;
        }
        unsafe {
            let Some(guard) = RawFdGuard::open_rw(&self.sensor_subdev, false) else {
                return;
            };
            for (cid, val_opt) in [
                (V4L2_CID_EXPOSURE, exp_opt),
                (V4L2_CID_ANALOGUE_GAIN, gain_opt),
            ] {
                if let Some(value) = val_opt {
                    if !is_control_manually_overridden(&self.sensor_subdev, cid) {
                        let mut c = V4l2Control { id: cid, value };
                        let _ = ioctl(guard.0, VIDIOC_S_CTRL, &mut c);
                    }
                }
            }
        }
    }
}
