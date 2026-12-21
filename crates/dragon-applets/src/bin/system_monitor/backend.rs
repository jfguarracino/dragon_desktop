//! Debian System Monitoring Backend for BesOS System Monitor (`bes-system-monitor`).
//!
//! Combines official Debian monitoring tools and libraries (`libproc2-0`, `procps`,
//! `util-linux` `findmnt`/`renice`, `lm-sensors`, `iproute2` `ss`/`ip`) with
//! real-time `/proc` & `/sys` kernel delta accounting.

#[path = "backend/cpu_mem.rs"]
mod cpu_mem;
#[path = "backend/format.rs"]
mod format;
#[path = "backend/fs_disk.rs"]
mod fs_disk;
#[path = "backend/model.rs"]
mod model;
#[path = "backend/net_sensors.rs"]
mod net_sensors;
#[path = "backend/process.rs"]
mod process;
#[path = "backend/sampler.rs"]
mod sampler;

#[cfg(test)]
pub use cpu_mem::{parse_debian_free_output, parse_proc_stat_jiffies};
pub use format::{format_bytes, format_rate, format_state_label, format_uptime};
#[cfg(test)]
pub use fs_disk::{parse_findmnt_json, parse_proc_diskstats_sectors};
#[cfg(test)]
pub use model::{CpuJiffies, ProcessEntry};
pub use model::{
    probe_debian_backend, MonitorSnapshot, ProcessScope, ProcessSortColumn, SIGCONT, SIGKILL,
    SIGSTOP, SIGTERM,
};
#[cfg(test)]
pub use net_sensors::{parse_proc_net_dev, parse_sensors_json, parse_ss_sockets};
#[cfg(test)]
pub use process::{parse_debian_ps_output, validate_controllable_pid};
pub use process::{
    current_username, filter_and_sort_processes, send_process_signal, set_process_nice,
};
pub use sampler::MonitorSampler;
