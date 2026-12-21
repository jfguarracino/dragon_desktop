//! Media Bus <-> V4L2 Bayer pixel format mapping and MIPI device path predicate.

use crate::v4l2::{
    V4L2_PIX_FMT_BGR24, V4L2_PIX_FMT_RGB24, V4L2_PIX_FMT_UYVY, V4L2_PIX_FMT_VYUY,
    V4L2_PIX_FMT_YUYV, V4L2_PIX_FMT_YVYU,
};

use super::abi::*;

/// Returns true if `device_path` is a MIPI virtual path (`mipi:...`).
pub fn is_mipi_device_path(device_path: &str) -> bool {
    device_path.starts_with("mipi:")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BayerOrder {
    Bggr,
    Gbrg,
    Grbg,
    Rggb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BayerLayout {
    Raw8,
    Raw10Unpacked16Le,
    Raw10MipiPacked,
    Raw12Unpacked16Le,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BayerSpec {
    pub order: BayerOrder,
    pub layout: BayerLayout,
}

pub fn pixfmt_to_bayer_spec(pixfmt: u32) -> Option<BayerSpec> {
    use BayerLayout::*;
    use BayerOrder::*;
    match pixfmt {
        V4L2_PIX_FMT_SBGGR8 => Some(BayerSpec { order: Bggr, layout: Raw8 }),
        V4L2_PIX_FMT_SGBRG8 => Some(BayerSpec { order: Gbrg, layout: Raw8 }),
        V4L2_PIX_FMT_SGRBG8 => Some(BayerSpec { order: Grbg, layout: Raw8 }),
        V4L2_PIX_FMT_SRGGB8 => Some(BayerSpec { order: Rggb, layout: Raw8 }),

        V4L2_PIX_FMT_SBGGR10 => Some(BayerSpec { order: Bggr, layout: Raw10Unpacked16Le }),
        V4L2_PIX_FMT_SGBRG10 => Some(BayerSpec { order: Gbrg, layout: Raw10Unpacked16Le }),
        V4L2_PIX_FMT_SGRBG10 => Some(BayerSpec { order: Grbg, layout: Raw10Unpacked16Le }),
        V4L2_PIX_FMT_SRGGB10 => Some(BayerSpec { order: Rggb, layout: Raw10Unpacked16Le }),

        V4L2_PIX_FMT_SBGGR10P => Some(BayerSpec { order: Bggr, layout: Raw10MipiPacked }),
        V4L2_PIX_FMT_SGBRG10P => Some(BayerSpec { order: Gbrg, layout: Raw10MipiPacked }),
        V4L2_PIX_FMT_SGRBG10P => Some(BayerSpec { order: Grbg, layout: Raw10MipiPacked }),
        V4L2_PIX_FMT_SRGGB10P => Some(BayerSpec { order: Rggb, layout: Raw10MipiPacked }),

        V4L2_PIX_FMT_SBGGR12 => Some(BayerSpec { order: Bggr, layout: Raw12Unpacked16Le }),
        V4L2_PIX_FMT_SGBRG12 => Some(BayerSpec { order: Gbrg, layout: Raw12Unpacked16Le }),
        V4L2_PIX_FMT_SGRBG12 => Some(BayerSpec { order: Grbg, layout: Raw12Unpacked16Le }),
        V4L2_PIX_FMT_SRGGB12 => Some(BayerSpec { order: Rggb, layout: Raw12Unpacked16Le }),
        _ => None,
    }
}

pub fn mbus_to_v4l2_candidates(code: u32) -> &'static [u32] {
    match code {
        MEDIA_BUS_FMT_SBGGR10_1X10 => &[V4L2_PIX_FMT_SBGGR10, V4L2_PIX_FMT_SBGGR10P],
        MEDIA_BUS_FMT_SGBRG10_1X10 => &[V4L2_PIX_FMT_SGBRG10, V4L2_PIX_FMT_SGBRG10P],
        MEDIA_BUS_FMT_SGRBG10_1X10 => &[V4L2_PIX_FMT_SGRBG10, V4L2_PIX_FMT_SGRBG10P],
        MEDIA_BUS_FMT_SRGGB10_1X10 => &[V4L2_PIX_FMT_SRGGB10, V4L2_PIX_FMT_SRGGB10P],
        MEDIA_BUS_FMT_SBGGR8_1X8 => &[V4L2_PIX_FMT_SBGGR8],
        MEDIA_BUS_FMT_SGBRG8_1X8 => &[V4L2_PIX_FMT_SGBRG8],
        MEDIA_BUS_FMT_SGRBG8_1X8 => &[V4L2_PIX_FMT_SGRBG8],
        MEDIA_BUS_FMT_SRGGB8_1X8 => &[V4L2_PIX_FMT_SRGGB8],
        MEDIA_BUS_FMT_SBGGR12_1X12 => &[V4L2_PIX_FMT_SBGGR12],
        MEDIA_BUS_FMT_SGBRG12_1X12 => &[V4L2_PIX_FMT_SGBRG12],
        MEDIA_BUS_FMT_SGRBG12_1X12 => &[V4L2_PIX_FMT_SGRBG12],
        MEDIA_BUS_FMT_SRGGB12_1X12 => &[V4L2_PIX_FMT_SRGGB12],
        MEDIA_BUS_FMT_YUYV8_1X16 | MEDIA_BUS_FMT_YUYV8_2X8 => &[V4L2_PIX_FMT_YUYV],
        MEDIA_BUS_FMT_UYVY8_1X16 | MEDIA_BUS_FMT_UYVY8_2X8 => &[V4L2_PIX_FMT_UYVY],
        MEDIA_BUS_FMT_VYUY8_1X16 => &[V4L2_PIX_FMT_VYUY],
        MEDIA_BUS_FMT_YVYU8_1X16 => &[V4L2_PIX_FMT_YVYU],
        MEDIA_BUS_FMT_RGB888_1X24 => &[V4L2_PIX_FMT_RGB24, V4L2_PIX_FMT_BGR24],
        MEDIA_BUS_FMT_BGR888_1X24 => &[V4L2_PIX_FMT_BGR24, V4L2_PIX_FMT_RGB24],
        _ => &[],
    }
}

pub fn is_supported_mbus_code(code: u32) -> bool {
    !mbus_to_v4l2_candidates(code).is_empty()
}

pub(crate) fn mbus_priority(code: u32) -> u32 {
    match code {
        // Prefer 10-bit Bayer (native OV01A10 / Intel IPU6), then 12-bit, then 8-bit, then YUV/RGB
        MEDIA_BUS_FMT_SGRBG10_1X10
        | MEDIA_BUS_FMT_SBGGR10_1X10
        | MEDIA_BUS_FMT_SGBRG10_1X10
        | MEDIA_BUS_FMT_SRGGB10_1X10 => 100,
        MEDIA_BUS_FMT_SGRBG12_1X12
        | MEDIA_BUS_FMT_SBGGR12_1X12
        | MEDIA_BUS_FMT_SGBRG12_1X12
        | MEDIA_BUS_FMT_SRGGB12_1X12 => 90,
        MEDIA_BUS_FMT_SGRBG8_1X8
        | MEDIA_BUS_FMT_SBGGR8_1X8
        | MEDIA_BUS_FMT_SGBRG8_1X8
        | MEDIA_BUS_FMT_SRGGB8_1X8 => 80,
        MEDIA_BUS_FMT_YUYV8_1X16 | MEDIA_BUS_FMT_YUYV8_2X8 | MEDIA_BUS_FMT_UYVY8_1X16 => 70,
        MEDIA_BUS_FMT_RGB888_1X24 | MEDIA_BUS_FMT_BGR888_1X24 => 65,
        _ => 0,
    }
}
