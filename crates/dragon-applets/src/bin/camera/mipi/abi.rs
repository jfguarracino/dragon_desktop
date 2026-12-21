//! Exact Linux x86_64 Media Controller, V4L2 Subdev & Multi-Planar Kernel ABI.
//! Verified against kernel 6.14 uapi headers (`linux/media.h`, `linux/v4l2-subdev.h`,
//! `linux/videodev2.h`, `linux/media-bus-format.h`).

use std::ffi::c_ulong;

pub use crate::v4l2::{V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE, V4L2_CAP_VIDEO_CAPTURE_MPLANE};

pub const MEDIA_IOC_DEVICE_INFO: c_ulong = 0xc100_7c00;
pub const MEDIA_IOC_SETUP_LINK: c_ulong = 0xc034_7c03;
pub const MEDIA_IOC_G_TOPOLOGY: c_ulong = 0xc048_7c04;

pub const MEDIA_ENT_F_IO_V4L: u32 = 0x0001_0001;
pub const MEDIA_ENT_F_CAM_SENSOR: u32 = 0x0002_0001;
pub const MEDIA_ENT_F_PROC_VIDEO_PIXEL_ENC_CONV: u32 = 0x0000_4003;
pub const MEDIA_ENT_F_PROC_VIDEO_SCALER: u32 = 0x0000_4005;
pub const MEDIA_ENT_F_PROC_VIDEO_ISP: u32 = 0x0000_4009;
pub const MEDIA_ENT_F_VID_MUX: u32 = 0x0000_5001;
pub const MEDIA_ENT_F_VID_IF_BRIDGE: u32 = 0x0000_5002;

pub const MEDIA_PAD_FL_SINK: u32 = 1 << 0;
pub const MEDIA_PAD_FL_SOURCE: u32 = 1 << 1;

pub const MEDIA_LNK_FL_ENABLED: u32 = 1 << 0;
pub const MEDIA_LNK_FL_IMMUTABLE: u32 = 1 << 1;
pub const MEDIA_LNK_FL_LINK_TYPE_MASK: u32 = 0xf << 28;
pub const MEDIA_LNK_FL_DATA_LINK: u32 = 0 << 28;
pub const MEDIA_LNK_FL_INTERFACE_LINK: u32 = 1 << 28;

pub const V4L2_CAP_IO_MC: u32 = 0x2000_0000;
pub const V4L2_BUF_TYPE_VIDEO_OUTPUT: u32 = 2;

pub const V4L2_SUBDEV_FORMAT_ACTIVE: u32 = 1;
pub const V4L2_SUBDEV_CLIENT_CAP_STREAMS: u64 = 1 << 0;
pub const V4L2_SUBDEV_ROUTE_FL_ACTIVE: u32 = 1 << 0;

pub const VIDIOC_SUBDEV_ENUM_MBUS_CODE: c_ulong = 0xc030_5602;
pub const VIDIOC_SUBDEV_G_FMT: c_ulong = 0xc058_5604;
pub const VIDIOC_SUBDEV_S_FMT: c_ulong = 0xc058_5605;
pub const VIDIOC_SUBDEV_ENUM_FRAME_SIZE: c_ulong = 0xc040_564a;
pub const VIDIOC_SUBDEV_S_CLIENT_CAP: c_ulong = 0xc008_5666;
pub const VIDIOC_SUBDEV_S_ROUTING_610: c_ulong = 0xc040_5627; // Kernel 6.10+ (64 bytes)
pub const VIDIOC_SUBDEV_S_ROUTING_LEGACY: c_ulong = 0xc028_5627; // Kernel <=6.9 (40 bytes)

// Sensor subdevice controls
pub const V4L2_CID_EXPOSURE: u32 = 0x0098_0911;
pub const V4L2_CID_HFLIP: u32 = 0x0098_0914;
pub const V4L2_CID_VFLIP: u32 = 0x0098_0915;
#[allow(dead_code)]
pub const V4L2_CID_VBLANK: u32 = 0x009e_0901;
#[allow(dead_code)]
pub const V4L2_CID_HBLANK: u32 = 0x009e_0902;
pub const V4L2_CID_ANALOGUE_GAIN: u32 = 0x009e_0903;
pub const V4L2_CID_DIGITAL_GAIN: u32 = 0x009f_0905;

pub(crate) const SENSOR_CONTROL_IDS: &[u32] = &[
    V4L2_CID_EXPOSURE,
    V4L2_CID_ANALOGUE_GAIN,
    V4L2_CID_DIGITAL_GAIN,
    V4L2_CID_HFLIP,
    V4L2_CID_VFLIP,
];

// Media bus pixel codes (`linux/media-bus-format.h`)
pub const MEDIA_BUS_FMT_RGB888_1X24: u32 = 0x100a;
pub const MEDIA_BUS_FMT_BGR888_1X24: u32 = 0x1013;
pub const MEDIA_BUS_FMT_UYVY8_1X16: u32 = 0x200f;
pub const MEDIA_BUS_FMT_VYUY8_1X16: u32 = 0x2010;
pub const MEDIA_BUS_FMT_YUYV8_1X16: u32 = 0x2011;
pub const MEDIA_BUS_FMT_YVYU8_1X16: u32 = 0x2012;
pub const MEDIA_BUS_FMT_UYVY8_2X8: u32 = 0x2006;
pub const MEDIA_BUS_FMT_YUYV8_2X8: u32 = 0x2008;

pub const MEDIA_BUS_FMT_SBGGR8_1X8: u32 = 0x3001;
pub const MEDIA_BUS_FMT_SGRBG8_1X8: u32 = 0x3002;
pub const MEDIA_BUS_FMT_SGBRG8_1X8: u32 = 0x3013;
pub const MEDIA_BUS_FMT_SRGGB8_1X8: u32 = 0x3014;

pub const MEDIA_BUS_FMT_SBGGR10_1X10: u32 = 0x3007;
pub const MEDIA_BUS_FMT_SGRBG10_1X10: u32 = 0x300a;
pub const MEDIA_BUS_FMT_SGBRG10_1X10: u32 = 0x300e;
pub const MEDIA_BUS_FMT_SRGGB10_1X10: u32 = 0x300f;

pub const MEDIA_BUS_FMT_SBGGR12_1X12: u32 = 0x3008;
pub const MEDIA_BUS_FMT_SGBRG12_1X12: u32 = 0x3010;
pub const MEDIA_BUS_FMT_SGRBG12_1X12: u32 = 0x3011;
pub const MEDIA_BUS_FMT_SRGGB12_1X12: u32 = 0x3012;

// Raw Bayer V4L2 FourCC pixel formats (`linux/videodev2.h`)
pub const V4L2_PIX_FMT_SBGGR8: u32 = u32::from_le_bytes(*b"BA81");
pub const V4L2_PIX_FMT_SGBRG8: u32 = u32::from_le_bytes(*b"GBRG");
pub const V4L2_PIX_FMT_SGRBG8: u32 = u32::from_le_bytes(*b"GRBG");
pub const V4L2_PIX_FMT_SRGGB8: u32 = u32::from_le_bytes(*b"RGGB");

pub const V4L2_PIX_FMT_SBGGR10: u32 = u32::from_le_bytes(*b"BG10");
pub const V4L2_PIX_FMT_SGBRG10: u32 = u32::from_le_bytes(*b"GB10");
pub const V4L2_PIX_FMT_SGRBG10: u32 = u32::from_le_bytes(*b"BA10");
pub const V4L2_PIX_FMT_SRGGB10: u32 = u32::from_le_bytes(*b"RG10");

pub const V4L2_PIX_FMT_SBGGR10P: u32 = u32::from_le_bytes(*b"pBAA");
pub const V4L2_PIX_FMT_SGBRG10P: u32 = u32::from_le_bytes(*b"pGAA");
pub const V4L2_PIX_FMT_SGRBG10P: u32 = u32::from_le_bytes(*b"pgAA");
pub const V4L2_PIX_FMT_SRGGB10P: u32 = u32::from_le_bytes(*b"pRAA");

pub const V4L2_PIX_FMT_SBGGR12: u32 = u32::from_le_bytes(*b"BG12");
pub const V4L2_PIX_FMT_SGBRG12: u32 = u32::from_le_bytes(*b"GB12");
pub const V4L2_PIX_FMT_SGRBG12: u32 = u32::from_le_bytes(*b"BA12");
pub const V4L2_PIX_FMT_SRGGB12: u32 = u32::from_le_bytes(*b"RG12");

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MediaDeviceInfo {
    pub driver: [u8; 16],
    pub model: [u8; 32],
    pub serial: [u8; 40],
    pub bus_info: [u8; 32],
    pub media_version: u32,
    pub hw_revision: u32,
    pub driver_version: u32,
    pub reserved: [u32; 31],
}

impl Default for MediaDeviceInfo {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MediaV2Entity {
    pub id: u32,
    pub name: [u8; 64],
    pub function: u32,
    pub flags: u32,
    pub reserved: [u32; 5],
}

impl Default for MediaV2Entity {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MediaV2Interface {
    pub id: u32,
    pub intf_type: u32,
    pub flags: u32,
    pub reserved: [u32; 9],
    pub major: u32,
    pub minor: u32,
    pub raw_tail: [u32; 14],
}

impl Default for MediaV2Interface {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct MediaV2Pad {
    pub id: u32,
    pub entity_id: u32,
    pub flags: u32,
    pub index: u32,
    pub reserved: [u32; 4],
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct MediaV2Link {
    pub id: u32,
    pub source_id: u32,
    pub sink_id: u32,
    pub flags: u32,
    pub reserved: [u32; 6],
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct MediaV2Topology {
    pub topology_version: u64,
    pub num_entities: u32,
    pub reserved1: u32,
    pub ptr_entities: u64,
    pub num_interfaces: u32,
    pub reserved2: u32,
    pub ptr_interfaces: u64,
    pub num_pads: u32,
    pub reserved3: u32,
    pub ptr_pads: u64,
    pub num_links: u32,
    pub reserved4: u32,
    pub ptr_links: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MediaPadDesc {
    pub entity: u32,
    pub index: u16,
    pub _pad: u16,
    pub flags: u32,
    pub reserved: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MediaLinkDesc {
    pub source: MediaPadDesc,
    pub sink: MediaPadDesc,
    pub flags: u32,
    pub reserved: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2MbusFramefmt {
    pub width: u32,
    pub height: u32,
    pub code: u32,
    pub field: u32,
    pub colorspace: u32,
    pub ycbcr_enc: u16,
    pub quantization: u16,
    pub xfer_func: u16,
    pub flags: u16,
    pub reserved: [u16; 10],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2SubdevFormat {
    pub which: u32,
    pub pad: u32,
    pub format: V4l2MbusFramefmt,
    pub stream: u32,
    pub reserved: [u32; 7],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2SubdevMbusCodeEnum {
    pub pad: u32,
    pub index: u32,
    pub code: u32,
    pub which: u32,
    pub flags: u32,
    pub stream: u32,
    pub reserved: [u32; 6],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2SubdevFrameSizeEnum {
    pub index: u32,
    pub pad: u32,
    pub code: u32,
    pub min_width: u32,
    pub max_width: u32,
    pub min_height: u32,
    pub max_height: u32,
    pub which: u32,
    pub stream: u32,
    pub reserved: [u32; 7],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2SubdevClientCapability {
    pub capabilities: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2SubdevRoute {
    pub sink_pad: u32,
    pub sink_stream: u32,
    pub source_pad: u32,
    pub source_stream: u32,
    pub flags: u32,
    pub reserved: [u32; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2SubdevRouting610 {
    pub which: u32,
    pub len_routes: u32,
    pub routes: u64,
    pub num_routes: u32,
    pub reserved: [u32; 11],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2SubdevRoutingLegacy {
    pub which: u32,
    pub num_routes: u32,
    pub routes: u64,
    pub reserved: [u32; 6],
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct V4l2PlanePixFormat {
    pub sizeimage: u32,
    pub bytesperline: u32,
    pub reserved: [u16; 6],
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub struct V4l2PixFormatMplane {
    pub width: u32,
    pub height: u32,
    pub pixelformat: u32,
    pub field: u32,
    pub colorspace: u32,
    pub plane_fmt: [V4l2PlanePixFormat; 8],
    pub num_planes: u8,
    pub flags: u8,
    pub ycbcr_enc: u8,
    pub quantization: u8,
    pub xfer_func: u8,
    pub reserved: [u8; 7],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct V4l2FormatMplane {
    pub buf_type: u32,
    pub _pad: u32,
    pub pix_mp: V4l2PixFormatMplane,
    pub _raw_tail: [u8; 200 - 192],
}

impl Default for V4l2FormatMplane {
    fn default() -> Self {
        Self {
            buf_type: V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE,
            _pad: 0,
            pix_mp: V4l2PixFormatMplane::default(),
            _raw_tail: [0; 8],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2Plane {
    pub bytesused: u32,
    pub length: u32,
    pub m_offset: u64,
    pub data_offset: u32,
    pub reserved: [u32; 11],
}
