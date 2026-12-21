//! Unit tests for MIPI CSI-2 / Media Controller 6.14 ABI, Dell XPS 9315 IPU6/iVSC topology,
//! immutable side-branch isolation, and SoftISP Bayer demosaicing / AWB / AE.

use std::mem::size_of;

use crate::mipi::*;

#[test]
fn test_mipi_kernel_614_abi_struct_sizes() {
    assert_eq!(size_of::<MediaDeviceInfo>(), 256);
    assert_eq!(size_of::<MediaV2Topology>(), 72);
    assert_eq!(size_of::<MediaV2Entity>(), 96);
    assert_eq!(size_of::<MediaV2Interface>(), 112);
    assert_eq!(size_of::<MediaV2Pad>(), 32);
    assert_eq!(size_of::<MediaV2Link>(), 40);
    assert_eq!(size_of::<MediaPadDesc>(), 20);
    assert_eq!(size_of::<MediaLinkDesc>(), 52);
    assert_eq!(size_of::<V4l2MbusFramefmt>(), 48);
    assert_eq!(size_of::<V4l2SubdevFormat>(), 88);
    assert_eq!(size_of::<V4l2SubdevMbusCodeEnum>(), 48);
    assert_eq!(size_of::<V4l2SubdevFrameSizeEnum>(), 64);
    assert_eq!(size_of::<V4l2SubdevClientCapability>(), 8);
    assert_eq!(size_of::<V4l2SubdevRoute>(), 40);
    assert_eq!(size_of::<V4l2SubdevRouting610>(), 64);
    assert_eq!(size_of::<V4l2SubdevRoutingLegacy>(), 40);
    assert_eq!(size_of::<V4l2PlanePixFormat>(), 20);
    assert_eq!(size_of::<V4l2PixFormatMplane>(), 192);
    assert_eq!(size_of::<V4l2FormatMplane>(), 208);
    assert_eq!(size_of::<V4l2Plane>(), 64);
}

#[test]
fn test_dell_xps_9315_ipu6_ivsc_ov01a10_topology_resolution() {
    // Mirror the exact Dell XPS 9315 `/dev/media0` topology:
    // ov01a10 18-0036 -> Intel IVSC CSI -> Intel IPU6 CSI2 2 -> Intel IPU6 ISYS Capture 16..23
    let mut entities = Vec::new();
    let mut pads = Vec::new();
    let mut links = Vec::new();

    for c in 0..32u32 {
        let eid = 1 + c * 4;
        entities.push(GraphEntity {
            id: eid,
            name: format!("Intel IPU6 ISYS Capture {}", c),
            function: MEDIA_ENT_F_IO_V4L,
            devnode: Some(format!("/dev/video{}", c + 1)),
        });
        pads.push(GraphPad {
            id: 1000 + c,
            entity_id: eid,
            index: 0,
            flags: MEDIA_PAD_FL_SINK,
        });
    }

    for port in 0..4u32 {
        let cid = 129 + port * 10;
        entities.push(GraphEntity {
            id: cid,
            name: format!("Intel IPU6 CSI2 {}", port),
            function: MEDIA_ENT_F_VID_IF_BRIDGE,
            devnode: Some(format!("/dev/v4l-subdev{}", port)),
        });
        pads.push(GraphPad {
            id: 2000 + port * 16,
            entity_id: cid,
            index: 0,
            flags: MEDIA_PAD_FL_SINK,
        });
        for vc in 0..8u32 {
            let cap_idx = port * 8 + vc;
            let cap_eid = 1 + cap_idx * 4;
            pads.push(GraphPad {
                id: 2000 + port * 16 + 1 + vc,
                entity_id: cid,
                index: (vc + 1) as u16,
                flags: MEDIA_PAD_FL_SOURCE,
            });
            links.push(GraphLink {
                source_entity: cid,
                source_pad: (vc + 1) as u16,
                sink_entity: cap_eid,
                sink_pad: 0,
                flags: 0, // mutable, disabled by default
            });
        }
    }

    // Intel IVSC CSI (ent 233) & ov01a10 18-0036 (ent 248) wired to CSI2 port 2 (ent 149)
    entities.push(GraphEntity {
        id: 233,
        name: "Intel IVSC CSI".to_string(),
        function: MEDIA_ENT_F_VID_IF_BRIDGE,
        devnode: Some("/dev/v4l-subdev4".to_string()),
    });
    pads.push(GraphPad {
        id: 3000,
        entity_id: 233,
        index: 0,
        flags: MEDIA_PAD_FL_SINK,
    });
    pads.push(GraphPad {
        id: 3001,
        entity_id: 233,
        index: 1,
        flags: MEDIA_PAD_FL_SOURCE,
    });

    entities.push(GraphEntity {
        id: 248,
        name: "ov01a10 18-0036".to_string(),
        function: MEDIA_ENT_F_CAM_SENSOR,
        devnode: Some("/dev/v4l-subdev5".to_string()),
    });
    pads.push(GraphPad {
        id: 3010,
        entity_id: 248,
        index: 0,
        flags: MEDIA_PAD_FL_SOURCE,
    });

    links.push(GraphLink {
        source_entity: 248,
        source_pad: 0,
        sink_entity: 233,
        sink_pad: 0,
        flags: MEDIA_LNK_FL_ENABLED | MEDIA_LNK_FL_IMMUTABLE,
    });
    links.push(GraphLink {
        source_entity: 233,
        source_pad: 1,
        sink_entity: 149,
        sink_pad: 0,
        flags: MEDIA_LNK_FL_ENABLED | MEDIA_LNK_FL_IMMUTABLE,
    });

    let pipes = resolve_pipelines_from_graph(
        "/dev/media0",
        "intel-ipu6",
        "ipu6",
        &entities,
        &pads,
        &links,
    );
    assert_eq!(pipes.len(), 1);
    let p = &pipes[0];
    assert_eq!(p.friendly_name(), "Built-in MIPI Camera (OV01A10)");
    assert_eq!(p.virtual_device_id(), "mipi:/dev/media0:248");
    assert_eq!(p.sensor_subdev, "/dev/v4l-subdev5");
    assert_eq!(p.bridges.len(), 2);
    assert_eq!(p.bridges[0].entity_name, "Intel IVSC CSI");
    assert_eq!(p.bridges[0].devnode, "/dev/v4l-subdev4");
    assert_eq!((p.bridges[0].sink_pad, p.bridges[0].source_pad), (0, 1));
    assert_eq!(p.bridges[1].entity_name, "Intel IPU6 CSI2 2");
    assert_eq!(p.bridges[1].devnode, "/dev/v4l-subdev2");
    assert_eq!((p.bridges[1].sink_pad, p.bridges[1].source_pad), (0, 1));
    assert_eq!(p.capture_name, "Intel IPU6 ISYS Capture 16");
    assert_eq!(p.capture_video, "/dev/video17");
    assert_eq!(p.chain_links.len(), 3);
}

#[test]
fn test_softisp_bayer_10bit_unpacked_packed_and_8bit_color_accuracy() {
    // Pure Red 16x16 raw 10-bit unpacked Bayer frame (SGRBG10, Intel IPU6 format)
    // with 64-byte DMA row-stride padding.
    let (w, h) = (16usize, 16usize);
    let stride = 64usize; // padded beyond 16*2 = 32 bytes
    let mut raw10 = vec![0u8; h * stride];
    for y in 0..h {
        for x in 0..w {
            // SGRBG: (x&1==1 && y&1==0) is Red; others are dark (black level 64)
            let val: u16 = if (x & 1) == 1 && (y & 1) == 0 { 900 } else { 64 };
            let o = y * stride + x * 2;
            raw10[o..o + 2].copy_from_slice(&val.to_le_bytes());
        }
    }

    let mut isp = SoftIsp::new();
    let mut rgb = Vec::new();
    let luma = isp
        .process_bayer_frame(
            &raw10,
            w,
            h,
            stride,
            pixfmt_to_bayer_spec(V4L2_PIX_FMT_SGRBG10).unwrap(),
            &mut rgb,
        )
        .expect("SGRBG10 SoftISP failed");
    assert!(luma > 0.10, "Expected non-black luminance, got {}", luma);
    assert_eq!(rgb.len(), w * h * 3);
    let o = (8 * w + 8) * 3;
    assert!(
        rgb[o] > 200 && rgb[o + 1] < 10 && rgb[o + 2] < 10,
        "Expected vivid Red from SGRBG10, got {:?}",
        &rgb[o..o + 3]
    );

    // Gray-world AWB on a 10-bit MIPI packed (pBAA / SBGGR10P) frame
    let row_packed = (w * 5) / 4;
    let mut raw10p = vec![0u8; h * row_packed];
    for y in 0..h {
        let srow = &mut raw10p[y * row_packed..(y + 1) * row_packed];
        for grp in 0..(w / 4) {
            let mut vals = [0u16; 4];
            for (k, val) in vals.iter_mut().enumerate() {
                let x = grp * 4 + k;
                *val = match (x & 1, y & 1) {
                    (0, 0) => 300, // B
                    (1, 1) => 320, // R
                    _ => 500,      // G
                };
            }
            let bi = grp * 5;
            srow[bi] = (vals[0] >> 2) as u8;
            srow[bi + 1] = (vals[1] >> 2) as u8;
            srow[bi + 2] = (vals[2] >> 2) as u8;
            srow[bi + 3] = (vals[3] >> 2) as u8;
            srow[bi + 4] = ((vals[0] & 3)
                | ((vals[1] & 3) << 2)
                | ((vals[2] & 3) << 4)
                | ((vals[3] & 3) << 6)) as u8;
        }
    }
    let mut isp_awb = SoftIsp::new();
    for _ in 0..10 {
        isp_awb
            .process_bayer_frame(
                &raw10p,
                w,
                h,
                row_packed,
                pixfmt_to_bayer_spec(V4L2_PIX_FMT_SBGGR10P).unwrap(),
                &mut rgb,
            )
            .expect("SBGGR10P SoftISP failed");
    }
    let c = (8 * w + 8) * 3;
    let (r, g, b) = (rgb[c] as i32, rgb[c + 1] as i32, rgb[c + 2] as i32);
    assert!(
        (r - g).abs() <= 14 && (b - g).abs() <= 14 && g > 140,
        "AWB should neutralize green-dominant raw Bayer into gray, got ({},{},{})",
        r,
        g,
        b
    );

    let mut ae = SensorAeState {
        sensor_subdev: "/dev/null".to_string(),
        exp_min: 10,
        exp_max: 800,
        exp_cur: 300,
        has_exp: true,
        gain_min: 16,
        gain_max: 248,
        gain_cur: 48,
        has_gain: true,
    };
    let (e_up, _) = ae.compute_next_step(0.08);
    assert!(e_up.unwrap_or(0) > 300, "AE should increase exposure on dark image");
    let (e_dn, _) = ae.compute_next_step(0.85);
    assert!(e_dn.unwrap_or(999) < ae.exp_cur + 200 && e_dn.is_some());

    let mut yuyv = Vec::new();
    rgb24_to_yuyv(&rgb, w, h, &mut yuyv);
    assert_eq!(yuyv.len(), w * h * 2);
}

#[test]
fn test_immutable_side_branch_closure_isolation() {
    // Mirror vimc topology where Sensor A has IMMUTABLE links to both Raw Capture 0 and Debayer A,
    // and Debayer A has an enabled MUTABLE link to Scaler -> RGB/YUV Capture.
    let entities = vec![
        GraphEntity {
            id: 1,
            name: "Sensor A".into(),
            function: MEDIA_ENT_F_CAM_SENSOR,
            devnode: Some("/dev/v4l-subdev0".into()),
        },
        GraphEntity {
            id: 2,
            name: "Debayer A".into(),
            function: MEDIA_ENT_F_PROC_VIDEO_PIXEL_ENC_CONV,
            devnode: Some("/dev/v4l-subdev2".into()),
        },
        GraphEntity {
            id: 3,
            name: "Raw Capture 0".into(),
            function: MEDIA_ENT_F_IO_V4L,
            devnode: Some("/dev/video0".into()),
        },
        GraphEntity {
            id: 4,
            name: "Scaler".into(),
            function: MEDIA_ENT_F_PROC_VIDEO_SCALER,
            devnode: Some("/dev/v4l-subdev5".into()),
        },
        GraphEntity {
            id: 5,
            name: "RGB/YUV Capture".into(),
            function: MEDIA_ENT_F_IO_V4L,
            devnode: Some("/dev/video2".into()),
        },
    ];
    let pads = vec![
        GraphPad { id: 10, entity_id: 1, index: 0, flags: MEDIA_PAD_FL_SOURCE },
        GraphPad { id: 11, entity_id: 2, index: 0, flags: MEDIA_PAD_FL_SINK },
        GraphPad { id: 12, entity_id: 2, index: 1, flags: MEDIA_PAD_FL_SOURCE },
        GraphPad { id: 13, entity_id: 3, index: 0, flags: MEDIA_PAD_FL_SINK },
        GraphPad { id: 14, entity_id: 4, index: 0, flags: MEDIA_PAD_FL_SINK },
        GraphPad { id: 15, entity_id: 4, index: 1, flags: MEDIA_PAD_FL_SOURCE },
        GraphPad { id: 16, entity_id: 5, index: 0, flags: MEDIA_PAD_FL_SINK },
    ];
    let links = vec![
        GraphLink {
            source_entity: 1,
            source_pad: 0,
            sink_entity: 3,
            sink_pad: 0,
            flags: MEDIA_LNK_FL_ENABLED | MEDIA_LNK_FL_IMMUTABLE,
        },
        GraphLink {
            source_entity: 1,
            source_pad: 0,
            sink_entity: 2,
            sink_pad: 0,
            flags: MEDIA_LNK_FL_ENABLED | MEDIA_LNK_FL_IMMUTABLE,
        },
        GraphLink {
            source_entity: 2,
            source_pad: 1,
            sink_entity: 4,
            sink_pad: 0,
            flags: MEDIA_LNK_FL_ENABLED, // mutable
        },
        GraphLink {
            source_entity: 4,
            source_pad: 1,
            sink_entity: 5,
            sink_pad: 0,
            flags: MEDIA_LNK_FL_ENABLED | MEDIA_LNK_FL_IMMUTABLE,
        },
    ];

    let pipes =
        resolve_pipelines_from_graph("/dev/media0", "vimc", "vimc", &entities, &pads, &links);
    assert_eq!(pipes.len(), 1);
    let comp = compute_immutable_component(&pipes[0]);
    assert!(comp.contains(&1), "Sensor A must be in immutable component");
    assert!(comp.contains(&3), "Raw Capture 0 must be in immutable component");
    assert!(
        comp.contains(&2),
        "Debayer A (immutable fan-out) must be in immutable component"
    );
    assert!(
        !comp.contains(&4),
        "Scaler (behind mutable link) must NOT be in immutable component"
    );
    assert_eq!(
        pipes[0].entity_devnodes.get(&2).map(String::as_str),
        Some("/dev/v4l-subdev2")
    );
}
