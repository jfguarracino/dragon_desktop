//! Native Pure-Rust MIPI CSI-2 / Intel IPU6 / IPU3 Media Controller & Software ISP (`SoftISP`) Driver.
//!
//! Enables out-of-the-box webcam detection and live full-color capture on modern laptops with
//! MIPI CSI-2 cameras behind Intel IPU6/IPU3 & iVSC (e.g., Dell XPS 9315 with `ov01a10`,
//! ThinkPad X1 Carbon, HP Dragonfly, Surface) directly over mainline kernel Media Controller,
//! V4L2 Subdevice, V4L2 Streams Routing (6.10–6.14 ABI), and V4L2 Capture ioctls — with zero
//! proprietary userspace HAL blobs required.

#[path = "mipi/abi.rs"]
mod abi;
#[path = "mipi/ae.rs"]
mod ae;
#[path = "mipi/capture.rs"]
mod capture;
#[path = "mipi/discover.rs"]
mod discover;
#[path = "mipi/formats.rs"]
mod formats;
#[path = "mipi/graph.rs"]
mod graph;
#[path = "mipi/isp.rs"]
mod isp;
#[path = "mipi/isp_unpack.rs"]
mod isp_unpack;
#[path = "mipi/loopback.rs"]
mod loopback;
#[path = "mipi/pipeline.rs"]
mod pipeline;

#[allow(unused_imports)]
pub use abi::*;
#[allow(unused_imports)]
pub use ae::SensorAeState;
pub use capture::run_mipi_capture_session;
#[allow(unused_imports)]
pub use discover::{
    discover_mipi_pipelines, enumerate_mipi_cameras, resolve_mipi_device_id,
    set_mipi_sensor_control,
};
#[allow(unused_imports)]
pub use formats::{
    is_mipi_device_path, is_supported_mbus_code, mbus_to_v4l2_candidates, pixfmt_to_bayer_spec,
    BayerLayout, BayerOrder, BayerSpec,
};
#[allow(unused_imports)]
pub use graph::{
    compute_immutable_component, extract_sensor_model_name, resolve_pipelines_from_graph,
    GraphEntity, GraphLink, GraphPad, MipiPipeline, PipelineHop,
};
#[allow(unused_imports)]
pub use isp::SoftIsp;
#[allow(unused_imports)]
pub use isp_unpack::unpack_bayer_to_linear10;
#[allow(unused_imports)]
pub use loopback::{find_v4l2loopback_device, rgb24_to_yuyv, run_v4l2_loopback_bridge};
