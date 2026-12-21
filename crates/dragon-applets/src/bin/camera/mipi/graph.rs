//! Pure Media Controller graph model, shortest-path BFS pipeline resolver,
//! and immutable side-branch closure computation (100% unit-testable without kernel hardware).

use std::collections::{HashMap, HashSet, VecDeque};

use super::abi::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphEntity {
    pub id: u32,
    pub name: String,
    pub function: u32,
    pub devnode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphPad {
    pub id: u32,
    pub entity_id: u32,
    pub index: u16,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphLink {
    pub source_entity: u32,
    pub source_pad: u16,
    pub sink_entity: u32,
    pub sink_pad: u16,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineHop {
    pub entity_id: u32,
    pub entity_name: String,
    pub devnode: String,
    pub sink_pad: u16,
    pub source_pad: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MipiPipeline {
    pub media_path: String,
    pub media_driver: String,
    pub media_model: String,
    pub sensor_entity_id: u32,
    pub sensor_name: String,
    pub sensor_subdev: String,
    pub sensor_source_pad: u16,
    pub bridges: Vec<PipelineHop>,
    pub capture_entity_id: u32,
    pub capture_name: String,
    pub capture_video: String,
    pub capture_sink_pad: u16,
    /// Ordered list of links along `sensor -> bridges -> capture`
    pub chain_links: Vec<GraphLink>,
    /// All data links present on this media device (used to disable conflicting mutable links)
    pub all_data_links: Vec<GraphLink>,
    /// Map of entity_id -> `/dev/v4l-subdev*` or `/dev/video*` for syncing immutable side-branches
    pub entity_devnodes: HashMap<u32, String>,
}

impl MipiPipeline {
    /// Canonical `bes-camera` device identifier for this MIPI pipeline.
    pub fn virtual_device_id(&self) -> String {
        format!("mipi:{}:{}", self.media_path, self.sensor_entity_id)
    }

    /// Clean user-facing label (e.g., `"Built-in MIPI Camera (OV01A10)"`).
    pub fn friendly_name(&self) -> String {
        let model = extract_sensor_model_name(&self.sensor_name);
        if model.is_empty() {
            "Built-in MIPI Camera".to_string()
        } else {
            format!("Built-in MIPI Camera ({})", model)
        }
    }
}

/// Extracts a clean sensor model identifier from a kernel I2C entity name
/// (e.g., `"ov01a10 18-0036"` -> `"OV01A10"`, `"Sensor A"` -> `"Sensor A"`).
pub fn extract_sensor_model_name(entity_name: &str) -> String {
    let trimmed = entity_name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() >= 2
        && parts[1].contains('-')
        && parts[1].chars().all(|c| c.is_ascii_hexdigit() || c == '-')
    {
        return parts[0].to_ascii_uppercase();
    }
    trimmed.to_string()
}

/// Pure BFS pipeline resolver operating on a parsed Media Controller graph.
///
/// Finds every `MEDIA_ENT_F_CAM_SENSOR` entity and computes the shortest valid directed path
/// through any intermediate bridges/ISPs (`Intel IVSC CSI`, `Intel IPU6 CSI2 N`, `Debayer`,
/// `Scaler`, etc.) to a `MEDIA_ENT_F_IO_V4L` capture video node.
pub fn resolve_pipelines_from_graph(
    media_path: &str,
    media_driver: &str,
    media_model: &str,
    entities: &[GraphEntity],
    pads: &[GraphPad],
    links: &[GraphLink],
) -> Vec<MipiPipeline> {
    let ent_map: HashMap<u32, &GraphEntity> = entities.iter().map(|e| (e.id, e)).collect();
    let mut pads_by_ent: HashMap<u32, Vec<&GraphPad>> = HashMap::new();
    for p in pads {
        pads_by_ent.entry(p.entity_id).or_default().push(p);
    }

    // Adjacency: entity_id -> outgoing data links (sorted deterministically by sink pad/entity)
    let mut out_links: HashMap<u32, Vec<&GraphLink>> = HashMap::new();
    for l in links {
        out_links.entry(l.source_entity).or_default().push(l);
    }
    for v in out_links.values_mut() {
        v.sort_by_key(|l| (l.source_pad, l.sink_entity, l.sink_pad));
    }

    let mut sensors: Vec<&GraphEntity> = entities
        .iter()
        .filter(|e| e.function == MEDIA_ENT_F_CAM_SENSOR)
        .collect();
    sensors.sort_by_key(|e| e.id);

    let mut pipelines = Vec::new();
    for sensor in sensors {
        let Some(sensor_subdev) = sensor.devnode.clone() else {
            continue;
        };

        let mut queue: VecDeque<(u32, u16, Vec<GraphLink>)> = VecDeque::new();
        let mut visited: HashSet<u32> = HashSet::new();
        visited.insert(sensor.id);

        if let Some(first_links) = out_links.get(&sensor.id) {
            for &lnk in first_links {
                if visited.insert(lnk.sink_entity) {
                    queue.push_back((lnk.sink_entity, lnk.sink_pad, vec![lnk.clone()]));
                }
            }
        }

        let mut found: Option<MipiPipeline> = None;
        while let Some((cur_id, cur_sink_pad, chain)) = queue.pop_front() {
            let Some(cur_ent) = ent_map.get(&cur_id) else {
                continue;
            };

            if cur_ent.function == MEDIA_ENT_F_IO_V4L {
                if let Some(cap_dev) = cur_ent.devnode.clone() {
                    let mut bridges = Vec::new();
                    let mut valid_bridges = true;
                    for w in chain.windows(2) {
                        let (prev, next) = (&w[0], &w[1]);
                        let mid_id = prev.sink_entity;
                        if let Some(mid_ent) = ent_map.get(&mid_id) {
                            if let Some(mid_dev) = mid_ent.devnode.clone() {
                                bridges.push(PipelineHop {
                                    entity_id: mid_id,
                                    entity_name: mid_ent.name.clone(),
                                    devnode: mid_dev,
                                    sink_pad: prev.sink_pad,
                                    source_pad: next.source_pad,
                                });
                            } else {
                                valid_bridges = false;
                                break;
                            }
                        }
                    }
                    if valid_bridges {
                        let sensor_source_pad = chain.first().map(|l| l.source_pad).unwrap_or(0);
                        let entity_devnodes: HashMap<u32, String> = entities
                            .iter()
                            .filter_map(|e| e.devnode.as_ref().map(|d| (e.id, d.clone())))
                            .collect();
                        found = Some(MipiPipeline {
                            media_path: media_path.to_string(),
                            media_driver: media_driver.to_string(),
                            media_model: media_model.to_string(),
                            sensor_entity_id: sensor.id,
                            sensor_name: sensor.name.clone(),
                            sensor_subdev: sensor_subdev.clone(),
                            sensor_source_pad,
                            bridges,
                            capture_entity_id: cur_ent.id,
                            capture_name: cur_ent.name.clone(),
                            capture_video: cap_dev,
                            capture_sink_pad: cur_sink_pad,
                            chain_links: chain,
                            all_data_links: links.to_vec(),
                            entity_devnodes,
                        });
                        break;
                    }
                }
                continue;
            }

            // Only traverse plausible video bridge/ISP/converter entities
            let traversable = matches!(
                cur_ent.function,
                MEDIA_ENT_F_VID_IF_BRIDGE
                    | MEDIA_ENT_F_VID_MUX
                    | MEDIA_ENT_F_PROC_VIDEO_ISP
                    | MEDIA_ENT_F_PROC_VIDEO_SCALER
                    | MEDIA_ENT_F_PROC_VIDEO_PIXEL_ENC_CONV
            ) || (cur_ent.function >= 0x0002_0000 && cur_ent.devnode.is_some());

            if !traversable {
                continue;
            }

            if let Some(next_links) = out_links.get(&cur_id) {
                for &lnk in next_links {
                    let is_source = pads_by_ent
                        .get(&cur_id)
                        .and_then(|ps| ps.iter().find(|p| p.index == lnk.source_pad))
                        .map(|p| (p.flags & MEDIA_PAD_FL_SOURCE) != 0)
                        .unwrap_or(lnk.source_pad != cur_sink_pad);
                    if !is_source || !visited.insert(lnk.sink_entity) {
                        continue;
                    }
                    let mut next_chain = chain.clone();
                    next_chain.push(lnk.clone());
                    queue.push_back((lnk.sink_entity, lnk.sink_pad, next_chain));
                }
            }
        }

        if let Some(p) = found {
            pipelines.push(p);
        }
    }

    pipelines
}

/// Computes the undirected closure of our pipeline's entities across any `IMMUTABLE | ENABLED`
/// links. Kernel `media_pipeline_start()` validates the entire connected component of enabled
/// links, so any mutable link leaving this immutable closure (e.g. `Sensor -> [IMM] Debayer -> [MUT] Scaler`)
/// must be disabled, and any immutable side-branch subdev sink pads must have their formats synced.
pub fn compute_immutable_component(pipe: &MipiPipeline) -> HashSet<u32> {
    let mut comp: HashSet<u32> = HashSet::new();
    let mut q: VecDeque<u32> = VecDeque::new();
    for l in &pipe.chain_links {
        if comp.insert(l.source_entity) {
            q.push_back(l.source_entity);
        }
        if comp.insert(l.sink_entity) {
            q.push_back(l.sink_entity);
        }
    }
    while let Some(ent) = q.pop_front() {
        for lnk in &pipe.all_data_links {
            let imm_en = (lnk.flags & MEDIA_LNK_FL_IMMUTABLE) != 0
                && (lnk.flags & MEDIA_LNK_FL_ENABLED) != 0;
            if !imm_en {
                continue;
            }
            if lnk.source_entity == ent && comp.insert(lnk.sink_entity) {
                q.push_back(lnk.sink_entity);
            } else if lnk.sink_entity == ent && comp.insert(lnk.source_entity) {
                q.push_back(lnk.source_entity);
            }
        }
    }
    comp
}
