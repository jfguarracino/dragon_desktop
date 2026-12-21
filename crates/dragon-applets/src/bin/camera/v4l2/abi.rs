//! Exact x86_64 V4L2 kernel ABI constants, `#[repr(C)]` structures, and RAII device handles.
//!
//! Reuses POSIX `close`/`mmap`/`munmap` from `dragon_common::sys` and provides shared
//! `PollFd`, `RawFdGuard`, `MmapSlot`, and `V4l2Handle` wrappers for raw kernel V4L2 and `libv4l2`.

use std::ffi::{c_char, c_int, c_ulong, c_void, CString};

pub use dragon_common::sys::{
    close, mmap, munmap, MAP_FAILED, MAP_SHARED, PROT_READ, PROT_WRITE,
};

pub const VIDIOC_QUERYCAP: c_ulong = 0x8068_5600;
pub const VIDIOC_ENUM_FMT: c_ulong = 0xc040_5602;
pub const VIDIOC_ENUM_FRAMESIZES: c_ulong = 0xc02c_564a;
pub const VIDIOC_G_FMT: c_ulong = 0xc0d0_5604;
pub const VIDIOC_S_FMT: c_ulong = 0xc0d0_5605;
pub const VIDIOC_REQBUFS: c_ulong = 0xc014_5608;
pub const VIDIOC_QUERYBUF: c_ulong = 0xc058_5609;
pub const VIDIOC_QBUF: c_ulong = 0xc058_560f;
pub const VIDIOC_DQBUF: c_ulong = 0xc058_5611;
pub const VIDIOC_STREAMON: c_ulong = 0x4004_5612;
pub const VIDIOC_STREAMOFF: c_ulong = 0x4004_5613;
pub const VIDIOC_QUERYCTRL: c_ulong = 0xc044_5624;
pub const VIDIOC_G_CTRL: c_ulong = 0xc008_561b;
pub const VIDIOC_S_CTRL: c_ulong = 0xc008_561c;

pub const V4L2_BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
pub const V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE: u32 = 9;
pub const V4L2_MEMORY_MMAP: u32 = 1;
pub const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
pub const V4L2_CAP_VIDEO_CAPTURE_MPLANE: u32 = 0x0000_1000;
pub const V4L2_CAP_READWRITE: u32 = 0x0100_0000;
pub const V4L2_CAP_STREAMING: u32 = 0x0400_0000;
pub const V4L2_CAP_DEVICE_CAPS: u32 = 0x8000_0000;
pub const V4L2_BUF_FLAG_ERROR: u32 = 0x0000_0040;

pub const V4L2_PIX_FMT_RGB24: u32 = 0x3342_4752; // 'RGB3'
pub const V4L2_PIX_FMT_BGR24: u32 = 0x3352_4742; // 'BGR3'
pub const V4L2_PIX_FMT_XRGB32: u32 = 0x3432_5842; // 'BX24' (B,G,R,X in memory)
pub const V4L2_PIX_FMT_BGR32: u32 = 0x3452_4742; // 'BGR4' (B,G,R,X in memory)
pub const V4L2_PIX_FMT_XBGR32: u32 = 0x3432_5258; // 'XR24' (R,G,B,X in memory)
pub const V4L2_PIX_FMT_RGB32: u32 = 0x3442_4752; // 'RGB4' (X,R,G,B in memory)
pub const V4L2_PIX_FMT_RGB565: u32 = 0x5042_4752; // 'RGBP'
pub const V4L2_PIX_FMT_YUYV: u32 = 0x5659_5559; // 'YUYV'
pub const V4L2_PIX_FMT_UYVY: u32 = 0x5956_5955; // 'UYVY'
pub const V4L2_PIX_FMT_YVYU: u32 = 0x5559_5659; // 'YVYU'
pub const V4L2_PIX_FMT_VYUY: u32 = 0x5955_5956; // 'VYUY'
pub const V4L2_PIX_FMT_NV12: u32 = 0x3231_564e; // 'NV12'
pub const V4L2_PIX_FMT_NV21: u32 = 0x3132_564e; // 'NV21'
pub const V4L2_PIX_FMT_YUV420: u32 = 0x3231_5559; // 'YU12' (I420)
pub const V4L2_PIX_FMT_YVU420: u32 = 0x3231_5659; // 'YV12'
pub const V4L2_PIX_FMT_MJPEG: u32 = 0x4750_4a4d; // 'MJPG'
pub const V4L2_PIX_FMT_JPEG: u32 = 0x4745_504a; // 'JPEG'

pub const V4L2_COLORSPACE_DEFAULT: u32 = 0;
#[allow(dead_code)]
pub const V4L2_COLORSPACE_SMPTE170M: u32 = 1;
pub const V4L2_COLORSPACE_REC709: u32 = 3;
pub const V4L2_COLORSPACE_JPEG: u32 = 7;
pub const V4L2_COLORSPACE_SRGB: u32 = 8;

#[allow(dead_code)]
pub const V4L2_QUANTIZATION_DEFAULT: u32 = 0;
pub const V4L2_QUANTIZATION_FULL_RANGE: u32 = 1;
pub const V4L2_QUANTIZATION_LIM_RANGE: u32 = 2;

pub const V4L2_YCBCR_ENC_DEFAULT: u32 = 0;
pub const V4L2_YCBCR_ENC_709: u32 = 2;

pub const V4L2_FRMSIZE_TYPE_DISCRETE: u32 = 1;
pub const V4L2_FRMSIZE_TYPE_CONTINUOUS: u32 = 2;
pub const V4L2_FRMSIZE_TYPE_STEPWISE: u32 = 3;

pub const V4L2_CTRL_TYPE_INTEGER: u32 = 1;
pub const V4L2_CTRL_TYPE_BOOLEAN: u32 = 2;
pub const V4L2_CTRL_FLAG_DISABLED: u32 = 0x0001;
pub const V4L2_CTRL_FLAG_READ_ONLY: u32 = 0x0004;
pub const V4L2_CTRL_FLAG_INACTIVE: u32 = 0x0010;

/// Curated standard V4L2 camera controls (User + Camera Class).
pub const KNOWN_CAMERA_CONTROLS: &[u32] = &[
    0x0098_0900, // V4L2_CID_BRIGHTNESS
    0x0098_0901, // V4L2_CID_CONTRAST
    0x0098_0902, // V4L2_CID_SATURATION
    0x0098_0903, // V4L2_CID_HUE
    0x0098_090c, // V4L2_CID_AUTO_WHITE_BALANCE
    0x0098_091a, // V4L2_CID_WHITE_BALANCE_TEMPERATURE
    0x0098_0910, // V4L2_CID_GAMMA
    0x0098_0913, // V4L2_CID_GAIN
    0x0098_091b, // V4L2_CID_SHARPNESS
    0x0098_091c, // V4L2_CID_BACKLIGHT_COMPENSATION
    0x009a_0902, // V4L2_CID_EXPOSURE_ABSOLUTE
    0x009a_090c, // V4L2_CID_FOCUS_AUTO
    0x009a_090d, // V4L2_CID_ZOOM_ABSOLUTE
];

pub const O_RDONLY: c_int = 0;
pub const O_RDWR: c_int = 2;
pub const O_NONBLOCK: c_int = 0x800;
pub const POLLIN: i16 = 0x0001;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2Capability {
    pub driver: [u8; 16],
    pub card: [u8; 32],
    pub bus_info: [u8; 32],
    pub version: u32,
    pub capabilities: u32,
    pub device_caps: u32,
    pub reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2FmtDesc {
    pub index: u32,
    pub buf_type: u32,
    pub flags: u32,
    pub description: [u8; 32],
    pub pixelformat: u32,
    pub mbus_code: u32,
    pub reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2FrmsizeEnum {
    pub index: u32,
    pub pixel_format: u32,
    pub ftype: u32,
    /// Union: discrete (w, h) OR stepwise (min_w, max_w, step_w, min_h, max_h, step_h)
    pub data: [u32; 6],
    pub reserved: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2PixFormat {
    pub width: u32,
    pub height: u32,
    pub pixelformat: u32,
    pub field: u32,
    pub bytesperline: u32,
    pub sizeimage: u32,
    pub colorspace: u32,
    pub priv_: u32,
    pub flags: u32,
    pub encoding: u32,
    pub quantization: u32,
    pub xfer_func: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct V4l2Format {
    pub buf_type: u32,
    pub _pad: u32,
    pub pix: V4l2PixFormat,
    pub _raw_tail: [u8; 200 - 48],
}

impl Default for V4l2Format {
    fn default() -> Self {
        Self {
            buf_type: V4L2_BUF_TYPE_VIDEO_CAPTURE,
            _pad: 0,
            pix: V4l2PixFormat::default(),
            _raw_tail: [0; 152],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2RequestBuffers {
    pub count: u32,
    pub buf_type: u32,
    pub memory: u32,
    pub capabilities: u32,
    pub flags: u8,
    pub reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Timeval {
    pub tv_sec: i64,
    pub tv_usec: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2Timecode {
    pub ttype: u32,
    pub flags: u32,
    pub frames: u8,
    pub seconds: u8,
    pub minutes: u8,
    pub hours: u8,
    pub userbits: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2Buffer {
    pub index: u32,
    pub buf_type: u32,
    pub bytesused: u32,
    pub flags: u32,
    pub field: u32,
    pub _pad0: u32,
    pub timestamp: Timeval,
    pub timecode: V4l2Timecode,
    pub sequence: u32,
    pub memory: u32,
    pub m_offset: u64,
    pub length: u32,
    pub reserved2: u32,
    pub request_fd: i32,
    pub _pad1: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct V4l2QueryCtrl {
    pub id: u32,
    pub ctype: u32,
    pub name: [u8; 32],
    pub minimum: i32,
    pub maximum: i32,
    pub step: i32,
    pub default_value: i32,
    pub flags: u32,
    pub reserved: [u32; 2],
}

impl Default for V4l2QueryCtrl {
    fn default() -> Self {
        Self {
            id: 0,
            ctype: 0,
            name: [0; 32],
            minimum: 0,
            maximum: 0,
            step: 1,
            default_value: 0,
            flags: 0,
            reserved: [0; 2],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct V4l2Control {
    pub id: u32,
    pub value: i32,
}

#[repr(C)]
pub struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

#[link(name = ":libv4l2.so.0")]
extern "C" {
    fn v4l2_open(file: *const c_char, oflag: c_int, ...) -> c_int;
    fn v4l2_close(fd: c_int) -> c_int;
    fn v4l2_ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn v4l2_mmap(
        start: *mut c_void,
        length: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn v4l2_munmap(start: *mut c_void, length: usize) -> c_int;
}

extern "C" {
    pub fn open(pathname: *const c_char, flags: c_int, ...) -> c_int;
    pub fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    pub fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    pub fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    pub fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
}

/// Polls a file descriptor for readability with `timeout_ms`.
pub unsafe fn poll_readable(fd: c_int, timeout_ms: c_int) -> bool {
    let mut pfd = PollFd {
        fd,
        events: POLLIN,
        revents: 0,
    };
    poll(&mut pfd, 1, timeout_ms) > 0 && (pfd.revents & POLLIN) != 0
}

/// Owned POSIX file descriptor closed automatically on drop.
pub struct RawFdGuard(pub c_int);

impl RawFdGuard {
    pub unsafe fn open_flags(path: &str, flags: c_int) -> Option<Self> {
        let c_path = CString::new(path).ok()?;
        let fd = open(c_path.as_ptr(), flags);
        if fd < 0 { None } else { Some(Self(fd)) }
    }

    pub unsafe fn open_rw(path: &str, nonblock: bool) -> Option<Self> {
        let flags = if nonblock { O_RDWR | O_NONBLOCK } else { O_RDWR };
        Self::open_flags(path, flags)
    }
}

impl Drop for RawFdGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = close(self.0);
        }
    }
}

/// Mapped V4L2 MMAP capture buffer slot.
pub struct MmapSlot {
    pub ptr: *mut c_void,
    pub len: usize,
}

/// Thin RAII wrapper dispatching cleanly to either raw kernel V4L2 or `libv4l2`.
pub(crate) struct V4l2Handle {
    pub fd: c_int,
    pub via_libv4l2: bool,
}

impl V4l2Handle {
    pub unsafe fn open_raw(c_path: &CString) -> Option<Self> {
        let fd = open(c_path.as_ptr(), O_RDWR | O_NONBLOCK);
        (fd >= 0).then_some(Self {
            fd,
            via_libv4l2: false,
        })
    }

    pub unsafe fn open_raw_rdonly(c_path: &CString) -> Option<Self> {
        let fd = open(c_path.as_ptr(), O_RDONLY | O_NONBLOCK);
        (fd >= 0).then_some(Self {
            fd,
            via_libv4l2: false,
        })
    }

    pub unsafe fn open_libv4l2(c_path: &CString) -> Option<Self> {
        let fd = v4l2_open(c_path.as_ptr(), O_RDWR | O_NONBLOCK);
        (fd >= 0).then_some(Self {
            fd,
            via_libv4l2: true,
        })
    }

    pub unsafe fn ioctl_ptr<T>(&self, req: c_ulong, arg: *mut T) -> c_int {
        if self.via_libv4l2 {
            v4l2_ioctl(self.fd, req, arg)
        } else {
            ioctl(self.fd, req, arg)
        }
    }

    pub unsafe fn mmap_buf(&self, len: usize, offset: i64) -> *mut c_void {
        if self.via_libv4l2 {
            v4l2_mmap(
                std::ptr::null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                self.fd,
                offset,
            )
        } else {
            mmap(
                std::ptr::null_mut(),
                len,
                PROT_READ | PROT_WRITE,
                MAP_SHARED,
                self.fd,
                offset,
            )
        }
    }

    pub unsafe fn munmap_buf(&self, ptr: *mut c_void, len: usize) {
        if self.via_libv4l2 {
            let _ = v4l2_munmap(ptr, len);
        } else {
            let _ = munmap(ptr, len);
        }
    }
}

impl Drop for V4l2Handle {
    fn drop(&mut self) {
        unsafe {
            if self.via_libv4l2 {
                let _ = v4l2_close(self.fd);
            } else {
                let _ = close(self.fd);
            }
        }
    }
}
