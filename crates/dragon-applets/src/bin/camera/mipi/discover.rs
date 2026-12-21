//! Hardware Media Controller (`/dev/media0..15`) topology discovery, sensor capability
//! probing, and MIPI sensor subdevice control access.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::v4l2::{
    c_bytes_to_string, ioctl, query_v4l2_controls_fd, CameraControl, CameraDevice, CameraKind,
    RawFdGuard, Resolution, V4l2Control, O_RDONLY, VIDIOC_S_CTRL,
};

use super::abi::*;
use super::ae::mark_control_manual;
use super::formats::{is_supported_mbus_code, mbus_to_v4l2_candidates};
use super::graph::{resolve_pipelines_from_graph, GraphEntity, GraphLink, GraphPad, MipiPipeline};

type MediaTopology = (
    MediaDeviceInfo,
    Vec<GraphEntity>,
    Vec<GraphPad>,
    Vec<GraphLink>,
    Vec<String>,
);

fn resolve_char_devnode(major: u32, minor: u32) -> Option<String> {
    let uevent_path = format!("/sys/dev/char/{}:{}/uevent", major, minor);
    let txt = fs::read_to_string(uevent_path).ok()?;
    for line in txt.lines() {
        if let Some(name) = line.strip_prefix("DEVNAME=") {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                return Some(if trimmed.starts_with('/') {
                    trimmed.to_string()
                } else {
                    format!("/dev/{}", trimmed)
                });
            }
        }
    }
    None
}

fn read_media_topology(media_path: &str) -> Option<MediaTopology> {
    unsafe {
        let guard = RawFdGuard::open_rw(media_path, false)
            .or_else(|| RawFdGuard::open_flags(media_path, O_RDONLY))?;

        let mut info = MediaDeviceInfo::default();
        if ioctl(guard.0, MEDIA_IOC_DEVICE_INFO, &mut info) != 0 {
            return None;
        }

        let mut topo = MediaV2Topology::default();
        if ioctl(guard.0, MEDIA_IOC_G_TOPOLOGY, &mut topo) != 0 {
            return None;
        }
        let n_ents = topo.num_entities as usize;
        let n_intfs = topo.num_interfaces as usize;
        let n_pads = topo.num_pads as usize;
        let n_links = topo.num_links as usize;
        if n_ents == 0 || n_ents > 1024 || n_pads > 4096 || n_links > 8192 {
            return None;
        }

        let mut raw_ents = vec![MediaV2Entity::default(); n_ents];
        let mut raw_intfs = vec![MediaV2Interface::default(); n_intfs.max(1)];
        let mut raw_pads = vec![MediaV2Pad::default(); n_pads.max(1)];
        let mut raw_links = vec![MediaV2Link::default(); n_links.max(1)];

        topo.ptr_entities = raw_ents.as_mut_ptr() as u64;
        topo.ptr_interfaces = if n_intfs > 0 { raw_intfs.as_mut_ptr() as u64 } else { 0 };
        topo.ptr_pads = if n_pads > 0 { raw_pads.as_mut_ptr() as u64 } else { 0 };
        topo.ptr_links = if n_links > 0 { raw_links.as_mut_ptr() as u64 } else { 0 };

        if ioctl(guard.0, MEDIA_IOC_G_TOPOLOGY, &mut topo) != 0 {
            return None;
        }

        let mut intf_devnodes: HashMap<u32, String> = HashMap::new();
        for i in raw_intfs.iter().take(n_intfs) {
            if let Some(dev) = resolve_char_devnode(i.major, i.minor) {
                intf_devnodes.insert(i.id, dev);
            }
        }

        let mut ent_devnodes: HashMap<u32, String> = HashMap::new();
        for l in raw_links.iter().take(n_links) {
            if (l.flags & MEDIA_LNK_FL_LINK_TYPE_MASK) == MEDIA_LNK_FL_INTERFACE_LINK {
                let (src, dst) = (l.source_id, l.sink_id);
                if let Some(dev) = intf_devnodes.get(&src) {
                    ent_devnodes.insert(dst, dev.clone());
                }
            }
        }

        let mut all_mc_videos = Vec::new();
        let mut entities = Vec::with_capacity(n_ents);
        for e in &raw_ents {
            let (id, function) = (e.id, e.function);
            let name = c_bytes_to_string(&e.name);
            let devnode = ent_devnodes.get(&id).cloned();
            if function == MEDIA_ENT_F_IO_V4L {
                if let Some(ref d) = devnode {
                    if d.starts_with("/dev/video") {
                        all_mc_videos.push(d.clone());
                    }
                }
            }
            entities.push(GraphEntity {
                id,
                name,
                function,
                devnode,
            });
        }

        let mut pad_by_id: HashMap<u32, GraphPad> = HashMap::new();
        let mut pads = Vec::with_capacity(n_pads);
        for p in raw_pads.iter().take(n_pads) {
            let gp = GraphPad {
                id: p.id,
                entity_id: p.entity_id,
                index: p.index as u16,
                flags: p.flags,
            };
            pad_by_id.insert(gp.id, gp.clone());
            pads.push(gp);
        }

        let mut links = Vec::new();
        for l in raw_links.iter().take(n_links) {
            if (l.flags & MEDIA_LNK_FL_LINK_TYPE_MASK) == MEDIA_LNK_FL_DATA_LINK {
                let (src_id, dst_id) = (l.source_id, l.sink_id);
                if let (Some(sp), Some(dp)) = (pad_by_id.get(&src_id), pad_by_id.get(&dst_id)) {
                    links.push(GraphLink {
                        source_entity: sp.entity_id,
                        source_pad: sp.index,
                        sink_entity: dp.entity_id,
                        sink_pad: dp.index,
                        flags: l.flags,
                    });
                }
            }
        }

        Some((info, entities, pads, links, all_mc_videos))
    }
}

/// Discovers all Media Controller MIPI camera pipelines on `/dev/media0..15`,
/// returning `(pipelines, all_mc_video_nodes_to_hide_from_plain_v4l2)`.
pub fn discover_mipi_pipelines() -> (Vec<MipiPipeline>, HashSet<String>) {
    let mut pipelines = Vec::new();
    let mut mc_video_nodes = HashSet::new();

    for idx in 0..16 {
        let media_path = format!("/dev/media{}", idx);
        if !Path::new(&media_path).exists() {
            continue;
        }
        let Some((info, entities, pads, links, videos)) = read_media_topology(&media_path) else {
            continue;
        };
        let drv = c_bytes_to_string(&info.driver);
        let model = c_bytes_to_string(&info.model);
        let found = resolve_pipelines_from_graph(&media_path, &drv, &model, &entities, &pads, &links);
        if !found.is_empty() {
            mc_video_nodes.extend(videos);
            pipelines.extend(found);
        }
    }

    (pipelines, mc_video_nodes)
}

/// Queries supported media bus codes, resolutions, and sensor controls from a MIPI pipeline.
fn query_sensor_capabilities(pipe: &MipiPipeline) -> (Vec<u32>, Vec<Resolution>, Vec<CameraControl>) {
    let mut codes = Vec::new();
    let mut resolutions = Vec::new();
    let controls;

    unsafe {
        let Some(guard) = RawFdGuard::open_rw(&pipe.sensor_subdev, false) else {
            return (vec![], vec![Resolution { width: 1280, height: 800 }], vec![]);
        };

        for idx in 0..64u32 {
            let mut mce = V4l2SubdevMbusCodeEnum {
                pad: pipe.sensor_source_pad as u32,
                index: idx,
                which: V4L2_SUBDEV_FORMAT_ACTIVE,
                ..Default::default()
            };
            if ioctl(guard.0, VIDIOC_SUBDEV_ENUM_MBUS_CODE, &mut mce) != 0 {
                break;
            }
            if is_supported_mbus_code(mce.code) && !codes.contains(&mce.code) {
                codes.push(mce.code);
            }
        }

        for &code in &codes {
            for idx in 0..32u32 {
                let mut fse = V4l2SubdevFrameSizeEnum {
                    index: idx,
                    pad: pipe.sensor_source_pad as u32,
                    code,
                    which: V4L2_SUBDEV_FORMAT_ACTIVE,
                    ..Default::default()
                };
                if ioctl(guard.0, VIDIOC_SUBDEV_ENUM_FRAME_SIZE, &mut fse) != 0 {
                    break;
                }
                if fse.min_width == fse.max_width && fse.min_height == fse.max_height {
                    let r = Resolution {
                        width: fse.min_width,
                        height: fse.min_height,
                    };
                    if r.width >= 160 && r.height >= 120 && !resolutions.contains(&r) {
                        resolutions.push(r);
                    }
                } else {
                    for cand in [
                        Resolution { width: 1280, height: 800 },
                        Resolution { width: 1280, height: 720 },
                        Resolution { width: 640, height: 480 },
                    ] {
                        if cand.width >= fse.min_width
                            && cand.width <= fse.max_width
                            && cand.height >= fse.min_height
                            && cand.height <= fse.max_height
                            && !resolutions.contains(&cand)
                        {
                            resolutions.push(cand);
                        }
                    }
                }
            }
        }

        // Fallback to current active format via VIDIOC_SUBDEV_G_FMT
        if resolutions.is_empty() || codes.is_empty() {
            let mut gfmt = V4l2SubdevFormat {
                which: V4L2_SUBDEV_FORMAT_ACTIVE,
                pad: pipe.sensor_source_pad as u32,
                ..Default::default()
            };
            if ioctl(guard.0, VIDIOC_SUBDEV_G_FMT, &mut gfmt) == 0 {
                if gfmt.format.width >= 160 && gfmt.format.height >= 120 {
                    let r = Resolution {
                        width: gfmt.format.width,
                        height: gfmt.format.height,
                    };
                    if !resolutions.contains(&r) {
                        resolutions.push(r);
                    }
                }
                if is_supported_mbus_code(gfmt.format.code) && !codes.contains(&gfmt.format.code) {
                    codes.push(gfmt.format.code);
                }
            }
        }

        // Query real sensor hardware controls (Exposure, Analogue Gain, Digital Gain, Flips)
        controls = query_v4l2_controls_fd(guard.0, SENSOR_CONTROL_IDS);
    }

    if resolutions.is_empty() {
        resolutions.push(Resolution { width: 1280, height: 800 });
    }
    resolutions.sort_by_key(|r| std::cmp::Reverse(r.width * r.height));

    let v4l2_fmts: Vec<u32> = codes
        .iter()
        .filter_map(|&c| mbus_to_v4l2_candidates(c).first().copied())
        .collect();
    (v4l2_fmts, resolutions, controls)
}

/// Enumerates all discovered MIPI CSI-2 / Media Controller cameras as standard `CameraDevice`s,
/// along with the set of raw `V4L2_CAP_IO_MC` video device paths to hide from plain V4L2 listing.
pub fn enumerate_mipi_cameras() -> (Vec<CameraDevice>, HashSet<String>) {
    let (pipelines, hidden_videos) = discover_mipi_pipelines();
    let mut cams = Vec::new();
    for pipe in pipelines {
        let (native_formats, resolutions, controls) = query_sensor_capabilities(&pipe);
        let bus_info = format!(
            "mipi:{} ({} -> {})",
            pipe.media_path, pipe.sensor_name, pipe.capture_video
        );
        cams.push(CameraDevice {
            path: pipe.virtual_device_id(),
            name: pipe.friendly_name(),
            driver: if pipe.media_driver.is_empty() {
                "intel-ipu6".to_string()
            } else {
                pipe.media_driver.clone()
            },
            bus_info,
            kind: CameraKind::BuiltInMipi,
            native_formats,
            resolutions,
            controls,
        });
    }
    (cams, hidden_videos)
}

/// Parses `"mipi:/dev/media0:248"` and resolves its live `MipiPipeline`.
pub fn resolve_mipi_device_id(device_id: &str) -> Option<MipiPipeline> {
    let rest = device_id.strip_prefix("mipi:")?;
    let (media_path, ent_str) = rest.rsplit_once(':')?;
    let sensor_id: u32 = ent_str.parse().ok()?;
    let (pipelines, _) = discover_mipi_pipelines();
    pipelines
        .into_iter()
        .find(|p| p.media_path == media_path && p.sensor_entity_id == sensor_id)
}

/// Sets a real hardware control on a MIPI sensor subdevice (`mipi:/dev/media0:<id>`).
pub fn set_mipi_sensor_control(device_id: &str, ctrl_id: u32, value: i32) -> bool {
    let Some(pipe) = resolve_mipi_device_id(device_id) else {
        return false;
    };
    unsafe {
        let Some(guard) = RawFdGuard::open_rw(&pipe.sensor_subdev, false) else {
            return false;
        };
        let mut ctrl = V4l2Control { id: ctrl_id, value };
        let ok = ioctl(guard.0, VIDIOC_S_CTRL, &mut ctrl) == 0;
        if ok && (ctrl_id == V4L2_CID_EXPOSURE || ctrl_id == V4L2_CID_ANALOGUE_GAIN) {
            mark_control_manual(&pipe.sensor_subdev, ctrl_id);
        }
        ok
    }
}
