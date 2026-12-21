//! Unit tests for BesOS System Monitor (`bes-system-monitor`) Debian backend
//! parsers, real-time delta math, process filtering/sorting/safety guardrails,
//! Cairo graph auto-scaling, and Light/Dark theme CSS generation.

use dragon_ui::theme_model::BesTheme;

use crate::backend::{
    filter_and_sort_processes, format_bytes, format_rate, format_state_label, format_uptime,
    parse_debian_free_output, parse_debian_ps_output, parse_findmnt_json,
    parse_proc_diskstats_sectors, parse_proc_net_dev, parse_proc_stat_jiffies, parse_sensors_json,
    parse_ss_sockets, validate_controllable_pid, CpuJiffies, ProcessEntry, ProcessScope,
    ProcessSortColumn,
};
use crate::graphs::compute_auto_scale_peak;
use crate::gui::build_monitor_css;

#[test]
fn test_parse_debian_free_output_mem_and_swap() {
    let sample = "\
               total        used        free      shared  buff/cache   available
Mem:     4294967296  1073741824  2147483648   134217728  1073741824  3221225472
Swap:    1073741824   268435456   805306368
";
    let mem = parse_debian_free_output(sample).expect("parse free -b");
    assert_eq!(mem.total_bytes, 4_294_967_296);
    assert_eq!(mem.used_bytes, 1_073_741_824);
    assert_eq!(mem.available_bytes, 3_221_225_472);
    assert!((mem.used_pct - 25.0).abs() < 0.01);
    assert_eq!(mem.swap_total_bytes, 1_073_741_824);
    assert_eq!(mem.swap_used_bytes, 268_435_456);
    assert!((mem.swap_used_pct - 25.0).abs() < 0.01);
}

#[test]
fn test_parse_debian_ps_output_handles_spaces_in_comm() {
    let sample = "\
    1     0 root                             Ss    0.0   12345  102400    1   0       05:12 systemd
  412     1 besos                            Sl   12.5  204800 1048576    8  -5       02:41 Web Content
  888   412 besos                            R+   99.1    4096   16384    1  10       00:05 stress-ng
";
    let procs = parse_debian_ps_output(sample, 4 * 1024 * 1024 * 1024);
    assert_eq!(procs.len(), 3);
    assert_eq!(procs[0].pid, 1);
    assert_eq!(procs[0].name, "systemd");
    assert_eq!(procs[1].pid, 412);
    assert_eq!(procs[1].user, "besos");
    assert_eq!(procs[1].threads, 8);
    assert_eq!(procs[1].nice, -5);
    assert_eq!(procs[1].name, "Web Content");
    assert_eq!(procs[1].rss_bytes, 204_800 * 1024);
    assert_eq!(procs[2].state, "R+");
}

#[test]
fn test_parse_findmnt_json_filters_pseudo_and_extracts_ro_rw() {
    let sample = r#"{
        "filesystems": [
            {
                "target": "/",
                "source": "/dev/sda2",
                "fstype": "ext4",
                "size": 21474836480,
                "used": 6442450944,
                "avail": 15032385536,
                "use%": "30%",
                "options": "ro,relatime"
            },
            {
                "target": "/proc",
                "source": "proc",
                "fstype": "proc",
                "size": 0,
                "used": 0,
                "avail": 0,
                "use%": "-",
                "options": "rw"
            },
            {
                "target": "/home",
                "source": "/dev/mapper/bes-home",
                "fstype": "ext4",
                "size": 53687091200,
                "used": 10737418240,
                "avail": 42949672960,
                "use%": "20%",
                "options": "rw,relatime"
            }
        ]
    }"#;
    let fs_list = parse_findmnt_json(sample);
    assert_eq!(fs_list.len(), 2);
    assert_eq!(fs_list[0].target, "/");
    assert!(fs_list[0].read_only);
    assert!((fs_list[0].used_pct - 30.0).abs() < 0.01);
    assert_eq!(fs_list[1].target, "/home");
    assert!(!fs_list[1].read_only);
}

#[test]
fn test_parse_sensors_json_temps_fans_and_voltages() {
    let sample = r#"{
        "coretemp-isa-0000": {
            "Adapter": "ISA adapter",
            "Package id 0": {
                "temp1_input": 52.5,
                "temp1_max": 85.0,
                "temp1_crit": 100.0
            }
        },
        "thinkpad-isa-0000": {
            "Adapter": "ISA adapter",
            "fan1": {
                "fan1_input": 2400.0
            }
        }
    }"#;
    let sensors = parse_sensors_json(sample);
    assert_eq!(sensors.len(), 2);
    let fan = sensors.iter().find(|s| s.kind == "Fan").expect("fan");
    assert_eq!(fan.value, 2400.0);
    assert_eq!(fan.unit, "RPM");
    let temp = sensors
        .iter()
        .find(|s| s.kind == "Temperature")
        .expect("temp");
    assert_eq!(temp.value, 52.5);
    assert_eq!(temp.crit_value, Some(100.0));
}

#[test]
fn test_parse_ss_sockets_and_proc_net_and_diskstats() {
    let ss_out = "\
tcp LISTEN 0 128 0.0.0.0:22 0.0.0.0:*
tcp ESTAB  0 0   10.0.2.15:44120 93.184.216.34:443
udp UNCONN 0 0   0.0.0.0:5353 0.0.0.0:*
";
    let sock = parse_ss_sockets(ss_out);
    assert_eq!(sock.tcp_listen, 1);
    assert_eq!(sock.tcp_established, 1);
    assert_eq!(sock.udp_total, 1);
    assert_eq!(sock.listening_ports, vec!["TCP:22".to_string()]);

    let net_dev = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:   10000     100    0    0    0     0          0         0    10000     100    0    0    0     0       0          0
  eth0: 1048576     900    0    0    0     0          0         0   524288     400    0    0    0     0       0          0
";
    let nics = parse_proc_net_dev(net_dev);
    assert_eq!(nics.len(), 2);
    assert_eq!(nics[1], ("eth0".to_string(), 1_048_576, 524_288));

    let diskstats = "\
   8       0 sda 100 0 2000 10 50 0 4000 20 0 0 0
   8       1 sda1 100 0 2000 10 50 0 4000 20 0 0 0
 252       0 zram0 10 0 100 1 20 0 200 2 0 0 0
";
    // Only whole disks (sda + zram0), NOT sda1 partition!
    let (r, w) = parse_proc_diskstats_sectors(diskstats);
    assert_eq!((r, w), (2100, 4200));
}

#[test]
fn test_cpu_jiffies_delta_and_per_core_parsing() {
    let t0 = "\
cpu  100 0 100 800 0 0 0 0 0 0
cpu0 50  0 50  400 0 0 0 0 0 0
cpu1 50  0 50  400 0 0 0 0 0 0
";
    let t1 = "\
cpu  150 0 150 900 0 0 0 0 0 0
cpu0 100 0 100 400 0 0 0 0 0 0
cpu1 50  0 50  500 0 0 0 0 0 0
";
    let (tot0, cores0) = parse_proc_stat_jiffies(t0);
    let (tot1, cores1) = parse_proc_stat_jiffies(t1);
    let total_pct = CpuJiffies::delta_pct(tot0.unwrap(), tot1.unwrap());
    assert!((total_pct - 50.0).abs() < 0.01);
    assert_eq!(cores0.len(), 2);
    assert!((CpuJiffies::delta_pct(cores0[0], cores1[0]) - 100.0).abs() < 0.01);
    assert!((CpuJiffies::delta_pct(cores0[1], cores1[1]) - 0.0).abs() < 0.01);
}

#[test]
fn test_filter_sort_and_pid_safety_guardrails() {
    let sample = vec![
        ProcessEntry {
            pid: 10,
            ppid: 1,
            user: "root".into(),
            state: "S".into(),
            cpu_pct: 1.0,
            mem_pct: 2.0,
            rss_bytes: 20_000,
            vsz_bytes: 40_000,
            threads: 2,
            nice: 0,
            elapsed: "01:00".into(),
            name: "weston".into(),
            cmdline: "/usr/bin/weston".into(),
        },
        ProcessEntry {
            pid: 42,
            ppid: 10,
            user: "besos".into(),
            state: "R".into(),
            cpu_pct: 48.5,
            mem_pct: 5.0,
            rss_bytes: 80_000,
            vsz_bytes: 120_000,
            threads: 6,
            nice: 0,
            elapsed: "00:12".into(),
            name: "aronnax".into(),
            cmdline: "/usr/local/bin/aronnax".into(),
        },
    ];

    let by_cpu = filter_and_sort_processes(
        &sample,
        "",
        ProcessScope::All,
        "besos",
        ProcessSortColumn::Cpu,
        true,
    );
    assert_eq!(by_cpu[0].pid, 42);

    let mine = filter_and_sort_processes(
        &sample,
        "",
        ProcessScope::Mine,
        "besos",
        ProcessSortColumn::Name,
        false,
    );
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].name, "aronnax");

    let searched = filter_and_sort_processes(
        &sample,
        "west",
        ProcessScope::All,
        "besos",
        ProcessSortColumn::Pid,
        false,
    );
    assert_eq!(searched.len(), 1);
    assert_eq!(searched[0].pid, 10);

    assert!(validate_controllable_pid(0, 500).is_err());
    assert!(validate_controllable_pid(1, 500).is_err());
    assert!(validate_controllable_pid(500, 500).is_err());
    assert!(validate_controllable_pid(42, 500).is_ok());
}

#[test]
fn test_formatting_graph_scale_and_theme_css() {
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(2048), "2 KiB");
    assert_eq!(format_bytes(3 * 1024 * 1024), "3.0 MiB");
    assert_eq!(format_rate(1536.0), "1.5 KB/s");
    assert_eq!(format_uptime(3665.0), "1h 1m");
    assert_eq!(format_state_label("T+"), "Paused");
    assert_eq!(format_state_label("R"), "Running");

    assert_eq!(compute_auto_scale_peak(&[&[0.0, 100.0]], 16384.0), 16384.0);
    assert!(compute_auto_scale_peak(&[&[0.0, 500_000.0]], 16384.0) >= 1_048_576.0);

    let light_css = build_monitor_css(&BesTheme::default());
    let dark_css = build_monitor_css(&BesTheme::dark());
    assert!(light_css.contains(".mon-kpi-card"));
    assert!(light_css.contains("border-radius: 10px;"));
    assert!(light_css.contains(".mon-section-heading"));
    assert!(light_css.contains("#014D4E"));
    assert!(dark_css.contains("#00A896"));
    assert_ne!(light_css, dark_css);
}
