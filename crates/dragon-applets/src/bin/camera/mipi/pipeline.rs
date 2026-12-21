//! Media Controller link routing, V4L2 Subdev Streams Routing (6.10–6.14 + legacy fallback),
//! immutable side-branch syncing, and downstream media-bus format propagation.

use std::collections::HashSet;

use crate::v4l2::{ioctl, RawFdGuard, Resolution};

use super::abi::*;
use super::formats::mbus_priority;
use super::graph::{compute_immutable_component, GraphLink, MipiPipeline};

fn make_link_desc(lnk: &GraphLink, flags: u32) -> MediaLinkDesc {
    MediaLinkDesc {
        source: MediaPadDesc {
            entity: lnk.source_entity,
            index: lnk.source_pad,
            flags: MEDIA_PAD_FL_SOURCE,
            ..Default::default()
        },
        sink: MediaPadDesc {
            entity: lnk.sink_entity,
            index: lnk.sink_pad,
            flags: MEDIA_PAD_FL_SINK,
            ..Default::default()
        },
        flags,
        ..Default::default()
    }
}

unsafe fn setup_media_links(pipe: &MipiPipeline) -> Result<(), String> {
    let media_fd = RawFdGuard::open_rw(&pipe.media_path, false)
        .ok_or_else(|| format!("Could not open {} (permission denied)", pipe.media_path))?;

    // Disable any conflicting mutable enabled link touching our pipeline's immutable-connected
    // component so kernel `media_pipeline_start()` does not walk into unconfigured downstream
    // branches and fail with `-EPIPE` on STREAMON.
    let immutable_comp = compute_immutable_component(pipe);
    let chain_pairs: HashSet<(u32, u16, u32, u16)> = pipe
        .chain_links
        .iter()
        .map(|l| (l.source_entity, l.source_pad, l.sink_entity, l.sink_pad))
        .collect();

    for lnk in &pipe.all_data_links {
        if (lnk.flags & MEDIA_LNK_FL_IMMUTABLE) != 0 {
            continue;
        }
        let is_ours = chain_pairs.contains(&(
            lnk.source_entity,
            lnk.source_pad,
            lnk.sink_entity,
            lnk.sink_pad,
        ));
        let touches_comp = immutable_comp.contains(&lnk.source_entity)
            || immutable_comp.contains(&lnk.sink_entity);
        if !is_ours && (lnk.flags & MEDIA_LNK_FL_ENABLED) != 0 && touches_comp {
            let mut desc = make_link_desc(lnk, 0);
            let _ = ioctl(media_fd.0, MEDIA_IOC_SETUP_LINK, &mut desc);
        }
    }

    for lnk in &pipe.chain_links {
        if (lnk.flags & MEDIA_LNK_FL_IMMUTABLE) != 0 {
            continue;
        }
        let mut desc = make_link_desc(lnk, MEDIA_LNK_FL_ENABLED);
        if ioctl(media_fd.0, MEDIA_IOC_SETUP_LINK, &mut desc) != 0 {
            return Err(format!(
                "Failed to enable media link {}:{} -> {}:{} on {}",
                lnk.source_entity, lnk.source_pad, lnk.sink_entity, lnk.sink_pad, pipe.media_path
            ));
        }
    }

    Ok(())
}

unsafe fn configure_subdev_route_and_format(
    subdev_path: &str,
    sink_pad: u16,
    source_pad: u16,
    in_fmt: V4l2MbusFramefmt,
) -> V4l2MbusFramefmt {
    let Some(guard) = RawFdGuard::open_rw(subdev_path, false) else {
        return in_fmt;
    };

    // Enable V4L2 Streams client capability if supported (required by Intel IPU6 CSI2 on 6.10+)
    let mut cap = V4l2SubdevClientCapability {
        capabilities: V4L2_SUBDEV_CLIENT_CAP_STREAMS,
    };
    if ioctl(guard.0, VIDIOC_SUBDEV_S_CLIENT_CAP, &mut cap) == 0 {
        let mut route = V4l2SubdevRoute {
            sink_pad: sink_pad as u32,
            sink_stream: 0,
            source_pad: source_pad as u32,
            source_stream: 0,
            flags: V4L2_SUBDEV_ROUTE_FL_ACTIVE,
            ..Default::default()
        };
        let mut routing610 = V4l2SubdevRouting610 {
            which: V4L2_SUBDEV_FORMAT_ACTIVE,
            len_routes: 1,
            routes: &mut route as *mut V4l2SubdevRoute as u64,
            num_routes: 1,
            ..Default::default()
        };
        if ioctl(guard.0, VIDIOC_SUBDEV_S_ROUTING_610, &mut routing610) != 0 {
            let mut routing_legacy = V4l2SubdevRoutingLegacy {
                which: V4L2_SUBDEV_FORMAT_ACTIVE,
                num_routes: 1,
                routes: &mut route as *mut V4l2SubdevRoute as u64,
                ..Default::default()
            };
            let _ = ioctl(guard.0, VIDIOC_SUBDEV_S_ROUTING_LEGACY, &mut routing_legacy);
        }
    }

    // Set sink pad format propagating exact colorspace/quantization/xfer_func/field
    let mut sink_fmt = V4l2SubdevFormat {
        which: V4L2_SUBDEV_FORMAT_ACTIVE,
        pad: sink_pad as u32,
        format: in_fmt,
        stream: 0,
        ..Default::default()
    };
    let _ = ioctl(guard.0, VIDIOC_SUBDEV_S_FMT, &mut sink_fmt);

    // Then set (or read back) source pad format (some bridges like Debayer convert Bayer -> RGB888)
    let mut src_fmt = V4l2SubdevFormat {
        which: V4L2_SUBDEV_FORMAT_ACTIVE,
        pad: source_pad as u32,
        format: if sink_fmt.format.width > 0 && sink_fmt.format.code != 0 {
            sink_fmt.format
        } else {
            in_fmt
        },
        stream: 0,
        ..Default::default()
    };
    if ioctl(guard.0, VIDIOC_SUBDEV_S_FMT, &mut src_fmt) == 0 && src_fmt.format.width > 0 {
        src_fmt.format
    } else {
        // Fallback: query current source pad format in case bridge only accepts RGB/YUV output
        let mut gsrc = V4l2SubdevFormat {
            which: V4L2_SUBDEV_FORMAT_ACTIVE,
            pad: source_pad as u32,
            stream: 0,
            ..Default::default()
        };
        if ioctl(guard.0, VIDIOC_SUBDEV_G_FMT, &mut gsrc) == 0 && gsrc.format.width > 0 {
            gsrc.format
        } else {
            in_fmt
        }
    }
}

/// Propagates active media-bus format onto any `IMMUTABLE | ENABLED` side-branch subdevice sink
/// pads connected to `(src_entity_id, src_pad)` outside our primary chain so `v4l2_subdev_link_validate`
/// succeeds across immutable fan-out links (e.g., `Sensor A -> [IMM] Debayer A` while capturing raw).
unsafe fn sync_immutable_side_branches(
    pipe: &MipiPipeline,
    chain_pairs: &HashSet<(u32, u16, u32, u16)>,
    src_entity_id: u32,
    src_pad: u16,
    fmt: V4l2MbusFramefmt,
) {
    for lnk in &pipe.all_data_links {
        let imm_en = (lnk.flags & MEDIA_LNK_FL_IMMUTABLE) != 0
            && (lnk.flags & MEDIA_LNK_FL_ENABLED) != 0;
        if !imm_en || lnk.source_entity != src_entity_id || lnk.source_pad != src_pad {
            continue;
        }
        if chain_pairs.contains(&(
            lnk.source_entity,
            lnk.source_pad,
            lnk.sink_entity,
            lnk.sink_pad,
        )) {
            continue;
        }
        if let Some(devnode) = pipe.entity_devnodes.get(&lnk.sink_entity) {
            if devnode.contains("v4l-subdev") {
                if let Some(guard) = RawFdGuard::open_rw(devnode, false) {
                    let mut sf = V4l2SubdevFormat {
                        which: V4L2_SUBDEV_FORMAT_ACTIVE,
                        pad: lnk.sink_pad as u32,
                        format: fmt,
                        stream: 0,
                        ..Default::default()
                    };
                    let _ = ioctl(guard.0, VIDIOC_SUBDEV_S_FMT, &mut sf);
                }
            }
        }
    }
}

pub(crate) unsafe fn negotiate_mipi_pipeline(
    pipe: &MipiPipeline,
    requested_res: Resolution,
) -> Result<V4l2MbusFramefmt, String> {
    setup_media_links(pipe)?;

    let chain_pairs: HashSet<(u32, u16, u32, u16)> = pipe
        .chain_links
        .iter()
        .map(|l| (l.source_entity, l.source_pad, l.sink_entity, l.sink_pad))
        .collect();

    let sensor_fd = RawFdGuard::open_rw(&pipe.sensor_subdev, false)
        .ok_or_else(|| format!("Could not open sensor subdev {}", pipe.sensor_subdev))?;

    // Enumerate sensor media bus codes and pick highest-priority Bayer/YUV/RGB code
    let mut best_code: Option<u32> = None;
    let mut best_prio: u32 = 0;
    for idx in 0..64u32 {
        let mut mce = V4l2SubdevMbusCodeEnum {
            pad: pipe.sensor_source_pad as u32,
            index: idx,
            which: V4L2_SUBDEV_FORMAT_ACTIVE,
            ..Default::default()
        };
        if ioctl(sensor_fd.0, VIDIOC_SUBDEV_ENUM_MBUS_CODE, &mut mce) != 0 {
            break;
        }
        let p = mbus_priority(mce.code);
        if p > best_prio {
            best_prio = p;
            best_code = Some(mce.code);
        }
    }

    let mut sfmt = V4l2SubdevFormat {
        which: V4L2_SUBDEV_FORMAT_ACTIVE,
        pad: pipe.sensor_source_pad as u32,
        ..Default::default()
    };
    if let Some(code) = best_code {
        sfmt.format.width = requested_res.width;
        sfmt.format.height = requested_res.height;
        sfmt.format.code = code;
        sfmt.format.field = 1; // V4L2_FIELD_NONE
        let _ = ioctl(sensor_fd.0, VIDIOC_SUBDEV_S_FMT, &mut sfmt);
    } else {
        let _ = ioctl(sensor_fd.0, VIDIOC_SUBDEV_G_FMT, &mut sfmt);
    }

    let mut cur_fmt = sfmt.format;
    if cur_fmt.width < 160 {
        cur_fmt.width = requested_res.width;
    }
    if cur_fmt.height < 120 {
        cur_fmt.height = requested_res.height;
    }
    if cur_fmt.code == 0 {
        cur_fmt.code = best_code.unwrap_or(MEDIA_BUS_FMT_SGRBG10_1X10);
    }
    if cur_fmt.field == 0 {
        cur_fmt.field = 1;
    }

    drop(sensor_fd);

    sync_immutable_side_branches(
        pipe,
        &chain_pairs,
        pipe.sensor_entity_id,
        pipe.sensor_source_pad,
        cur_fmt,
    );

    // Propagate exact negotiated format (including colorspace/quantization/xfer_func) & routing downstream
    for hop in &pipe.bridges {
        cur_fmt = configure_subdev_route_and_format(
            &hop.devnode,
            hop.sink_pad,
            hop.source_pad,
            cur_fmt,
        );
        sync_immutable_side_branches(
            pipe,
            &chain_pairs,
            hop.entity_id,
            hop.source_pad,
            cur_fmt,
        );
    }

    Ok(cur_fmt)
}
