//! The many-class object detector (the DLL-labelled models from the Mac's onestage/dll_ds.py):
//! champions by name, minions by type, monsters, wards, companions, plants, structures, missiles,
//! ability effects and pings, and a separate model for the minimap's icons. Nothing here knows the
//! classes: they come from the sidecar JSON beside the `.onnx`, and each class's group (which
//! overlay layer draws it) from the sidecar too, or from its name.
//!
//! Sidecar (`<model>.json`), any of:
//! - a list of class names (dll_ds.py's `classes.json` as it is);
//! - `{"classes": [...], "groups": {"<class>": "<group>"}, "imgsz": 1280, "conf": 0.25,
//!   "iou": 0.7, "region": "minimap", "crop": [x0, y0, x1, y1]}`, where a class may also be
//!   `{"name": "...", "group": "..."}`. `crop` is fractions of the frame (dll_ds.py's `crop`: the
//!   model saw only that part), `region: "minimap"` marks the icon model.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use serde::Serialize;
use serde_json::Value;

use super::image::Image;
use super::onnx;
use super::yolo::{self, Det, Nms, Yolo};

/// Which overlay layer draws a class. Serialised as its lowercase name (the frontend's layer is
/// `obj_<group>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Champion,
    Minion,
    Monster,
    Ward,
    Companion,
    Plant,
    Structure,
    Missile,
    Effect,
    Ping,
    /// the icon model's detections, whatever they are (one layer for the minimap)
    Minimap,
    Other,
}

impl Group {
    pub fn parse(s: &str) -> Option<Group> {
        Some(match s.to_ascii_lowercase().as_str() {
            "champion" | "champions" | "hero" | "heroes" => Group::Champion,
            "minion" | "minions" => Group::Minion,
            "monster" | "monsters" => Group::Monster,
            "ward" | "wards" => Group::Ward,
            "companion" | "companions" | "pet" | "pets" => Group::Companion,
            "plant" | "plants" => Group::Plant,
            "structure" | "structures" | "building" | "buildings" => Group::Structure,
            "missile" | "missiles" => Group::Missile,
            "effect" | "effects" | "ability" | "abilities" => Group::Effect,
            "ping" | "pings" => Group::Ping,
            "minimap" => Group::Minimap,
            "other" => Group::Other,
            _ => return None,
        })
    }
}

/// Words in a class name that say its group, checked in this order (the first hit wins, so
/// "Turret Crystal" is a structure and "Zombie Ward" a ward).
const GROUP_WORDS: &[(Group, &[&str])] = &[
    (Group::Ping, &["ping"]),
    (Group::Missile, &["missile", "projectile"]),
    (
        Group::Effect,
        &["effect", "ability", "spell", "particle", "aoe", "zone"],
    ),
    (Group::Ward, &["ward", "trinket"]),
    (Group::Minion, &["minion"]),
    (
        Group::Structure,
        &[
            "turret",
            "tower",
            "inhibitor",
            "nexus",
            "crystal",
            "structure",
        ],
    ),
    (
        Group::Plant,
        &["plant", "blastcone", "scryer", "honeyfruit", "bloom"],
    ),
    (
        Group::Companion,
        &[
            "companion",
            "pet",
            "tibbers",
            "daisy",
            "voidling",
            "clone",
            "summon",
        ],
    ),
    (
        Group::Monster,
        &[
            "monster",
            "gromp",
            "krug",
            "raptor",
            "wolf",
            "sentinel",
            "brambleback",
            "scuttle",
            "crab",
            "drake",
            "dragon",
            "herald",
            "baron",
            "voidgrub",
            "grub",
            "atakhan",
            "camp",
        ],
    ),
    (
        Group::Other,
        &["hud_", "unmatched", "unknown", "background"],
    ),
];

/// A class's group from its name alone. Names that say nothing else are champions: the DLL names
/// champions by their Data Dragon id ("MissFortune"), which no other class shares.
pub fn group_of(name: &str) -> Group {
    let k: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .flat_map(char::to_lowercase)
        .collect();
    for (g, words) in GROUP_WORDS {
        if words.iter().any(|w| k.contains(w)) {
            return *g;
        }
    }
    Group::Champion
}

/// One class of a detector.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ObjClass {
    pub name: String,
    pub group: Group,
}

/// A detector's sidecar, parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct Sidecar {
    pub classes: Vec<ObjClass>,
    pub imgsz: Option<usize>,
    pub conf: Option<f32>,
    pub iou: Option<f32>,
    /// fractions of the frame the model looks at (None: all of it)
    pub crop: Option<[f64; 4]>,
    pub minimap: bool,
}

impl Sidecar {
    pub fn parse(v: &Value) -> Result<Sidecar> {
        let (list, obj) = match v {
            Value::Array(a) => (a, None),
            Value::Object(o) => (
                o.get("classes")
                    .or(o.get("names"))
                    .and_then(Value::as_array)
                    .ok_or_else(|| anyhow!("no \"classes\" list"))?,
                Some(o),
            ),
            _ => return Err(anyhow!("neither a class list nor an object")),
        };
        let minimap = obj.and_then(|o| o.get("region")).and_then(Value::as_str) == Some("minimap");
        let groups = obj.and_then(|o| o.get("groups")).and_then(Value::as_object);
        let mut classes = Vec::with_capacity(list.len());
        for (i, c) in list.iter().enumerate() {
            let (name, own) = match c {
                Value::String(s) => (s.clone(), None),
                Value::Object(o) => (
                    o.get("name")
                        .and_then(Value::as_str)
                        .ok_or_else(|| anyhow!("class {i} has no name"))?
                        .to_string(),
                    o.get("group").and_then(Value::as_str),
                ),
                _ => return Err(anyhow!("class {i} is neither a name nor an object")),
            };
            if name.is_empty() {
                return Err(anyhow!("class {i} has an empty name"));
            }
            let given = own.or_else(|| groups.and_then(|g| g.get(&name)).and_then(Value::as_str));
            let group = match given {
                Some(g) => Group::parse(g).ok_or_else(|| anyhow!("{name}: unknown group {g:?}"))?,
                None => group_of(&name),
            };
            classes.push(ObjClass { name, group });
        }
        if classes.is_empty() {
            return Err(anyhow!("no classes"));
        }
        let num = |k: &str| obj.and_then(|o| o.get(k)).and_then(Value::as_f64);
        let crop = match obj.and_then(|o| o.get("crop")) {
            None | Some(Value::Null) => None,
            Some(c) => {
                let a: Vec<f64> = c
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_f64).collect())
                    .unwrap_or_default();
                match a[..] {
                    [x0, y0, x1, y1]
                        if (0.0..=1.0).contains(&x0)
                            && (0.0..=1.0).contains(&y0)
                            && x1 > x0
                            && y1 > y0
                            && x1 <= 1.0
                            && y1 <= 1.0 =>
                    {
                        Some([x0, y0, x1, y1])
                    }
                    _ => return Err(anyhow!("crop must be [x0, y0, x1, y1] fractions")),
                }
            }
        };
        Ok(Sidecar {
            classes,
            imgsz: num("imgsz").map(|n| n as usize),
            conf: num("conf").map(|c| c as f32),
            iou: num("iou").map(|c| c as f32),
            crop,
            minimap,
        })
    }

    /// `<model>.json` beside the model.
    pub fn load(model: &Path) -> Result<Sidecar> {
        let side = model.with_extension("json");
        let text = std::fs::read_to_string(&side)
            .with_context(|| format!("reading {} (the class list)", side.display()))?;
        let v: Value =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", side.display()))?;
        Self::parse(&v).with_context(|| side.display().to_string())
    }

    /// The groups this detector can report (each once, in class order).
    pub fn groups(&self) -> Vec<Group> {
        let mut out = Vec::new();
        for c in &self.classes {
            let g = if self.minimap {
                Group::Minimap
            } else {
                c.group
            };
            if !out.contains(&g) {
                out.push(g);
            }
        }
        out
    }
}

/// One detection as the stream sends it: class index and name, its layer (`group`), what it is
/// (`kind`, the class's own group: differs from `group` only on the minimap), score, and the box
/// in recording pixels.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Obj {
    pub cls: usize,
    pub name: String,
    pub group: Group,
    pub kind: Group,
    pub score: f64,
    #[serde(rename = "box")]
    pub bbox: [i64; 4],
}

/// Detections in the frame's (or crop's) pixels -> stream objects: offset by the crop, scaled to
/// the recording, classes named. Detections of a class the sidecar doesn't list are dropped.
pub fn to_objects(dets: &[Det], side: &Sidecar, offset: (f32, f32), scale: f64) -> Vec<Obj> {
    let r = |v: f32, o: f32| ((v + o) as f64 * scale).round() as i64;
    dets.iter()
        .filter_map(|d| {
            let c = side.classes.get(d.cls)?;
            Some(Obj {
                cls: d.cls,
                name: c.name.clone(),
                group: if side.minimap {
                    Group::Minimap
                } else {
                    c.group
                },
                kind: c.group,
                score: (d.conf as f64 * 1000.0).round() / 1000.0,
                bbox: [
                    r(d.xyxy[0], offset.0),
                    r(d.xyxy[1], offset.1),
                    r(d.xyxy[2], offset.0),
                    r(d.xyxy[3], offset.1),
                ],
            })
        })
        .collect()
}

/// The pixel rectangle (x0, y0, x1, y1) of a fractional crop in a w x h frame.
pub fn crop_px(crop: [f64; 4], w: usize, h: usize) -> (i64, i64, i64, i64) {
    let (w, h) = (w as f64, h as f64);
    (
        (crop[0] * w).round() as i64,
        (crop[1] * h).round() as i64,
        (crop[2] * w).round() as i64,
        (crop[3] * h).round() as i64,
    )
}

/// A many-class detector and its classes.
pub struct ObjectDetector {
    pub yolo: Yolo,
    pub side: Sidecar,
}

impl ObjectDetector {
    /// The model and its sidecar; `conf` / `imgsz` apply when the sidecar doesn't say.
    pub fn load(
        path: &Path,
        prefer: onnx::Prefer,
        threads: usize,
        imgsz: usize,
        conf: f32,
    ) -> Result<ObjectDetector> {
        let side = Sidecar::load(path)?;
        let (session, device) = onnx::session(path, prefer, threads)?;
        Ok(ObjectDetector {
            yolo: Yolo {
                session,
                device,
                imgsz: side.imgsz.unwrap_or(imgsz),
                nms: Nms {
                    conf: side.conf.unwrap_or(conf),
                    iou: side.iou.unwrap_or(0.7),
                    agnostic: false,
                    max_det: 300,
                },
            },
            side,
        })
    }

    /// The objects in `frame` (the analysed frame), boxes in recording pixels (`scale` = recording
    /// height / analysed height).
    pub fn detect(&mut self, frame: &Image, scale: f64) -> Result<Vec<Obj>> {
        let (img, off) = match self.side.crop {
            Some(c) => {
                let (x0, y0, x1, y1) = crop_px(c, frame.w, frame.h);
                (frame.crop(x0, y0, x1, y1), (x0 as f32, y0 as f32))
            }
            None => (frame.clone(), (0.0, 0.0)),
        };
        if img.is_empty() {
            return Err(anyhow!("empty frame"));
        }
        let y = &mut self.yolo;
        let lb = yolo::letterbox_for(img.w, img.h, y.imgsz, 32);
        let (shape, out) = onnx::run(&mut y.session, [1, 3, lb.h, lb.w], yolo::input(&img, &lb))?;
        // 4 box rows and one per class: a sidecar written for another model is caught here
        if shape.len() != 3 || shape[1] as usize != 4 + self.side.classes.len() {
            return Err(anyhow!(
                "the model's output {shape:?} doesn't fit its {} sidecar classes",
                self.side.classes.len()
            ));
        }
        let dets = yolo::postprocess(&out, &shape, &lb, img.w, img.h, &y.nms);
        Ok(to_objects(&dets, &self.side, off, scale))
    }
}

/// Names the champion boxes from the object detector's champion classes (when the champion
/// detector is replaced): per box, the best-overlapping champion detection scores its class.
/// Returns (vocab, logits per box) in the identity CNN's shape (-inf: no answer).
pub fn champion_logits(
    objs: &[Obj],
    boxes: &[[f32; 4]],
    scale: f64,
) -> (Vec<String>, Vec<Vec<f32>>) {
    let mut vocab: Vec<String> = Vec::new();
    for o in objs.iter().filter(|o| o.group == Group::Champion) {
        if !vocab.contains(&o.name) {
            vocab.push(o.name.clone());
        }
    }
    let logits = boxes
        .iter()
        .map(|b| {
            let mut l = vec![f32::NEG_INFINITY; vocab.len()];
            let best = objs
                .iter()
                .filter(|o| o.group == Group::Champion)
                .map(|o| {
                    let ob = o.bbox.map(|v| (v as f64 / scale) as f32);
                    (yolo::iou(b, &ob), o)
                })
                .filter(|(iou, _)| *iou >= 0.5)
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, o)) = best {
                if let Some(i) = vocab.iter().position(|v| *v == o.name) {
                    l[i] = o.score as f32;
                }
            }
            l
        })
        .collect();
    (vocab, logits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_plain_class_list_is_a_sidecar() {
        let s = Sidecar::parse(&json!([
            "champion",
            "minion_caster",
            "turret_crystal",
            "ward"
        ]))
        .unwrap();
        let g: Vec<Group> = s.classes.iter().map(|c| c.group).collect();
        assert_eq!(
            g,
            [
                Group::Champion,
                Group::Minion,
                Group::Structure,
                Group::Ward
            ]
        );
        assert_eq!(
            (s.imgsz, s.conf, s.crop, s.minimap),
            (None, None, None, false)
        );
    }

    #[test]
    fn groups_come_from_the_names_of_the_new_classes() {
        for (name, g) in [
            ("Samira", Group::Champion),
            ("MissFortune", Group::Champion),
            ("Melee Minion", Group::Minion),
            ("Super Minion", Group::Minion),
            ("Gromp", Group::Monster),
            ("Blue Sentinel", Group::Monster),
            ("Zombie Ward", Group::Ward),
            ("Control Ward", Group::Ward),
            ("Outer Turret", Group::Structure),
            ("Turret Crystal", Group::Structure),
            ("Inhibitor", Group::Structure),
            ("Nexus", Group::Structure),
            ("Blast Cone", Group::Plant),
            ("plant", Group::Plant),
            ("pet", Group::Companion),
            ("ThreshQMissile", Group::Missile),
            ("Ability Effect", Group::Effect),
            ("Danger Ping", Group::Ping),
            ("hud_hidden_ally", Group::Other),
            ("unmatched", Group::Other),
        ] {
            assert_eq!(group_of(name), g, "{name}");
        }
    }

    #[test]
    fn the_sidecar_can_say_the_group_and_the_model_settings() {
        let s = Sidecar::parse(&json!({
            "classes": ["Samira", {"name": "Tibbers", "group": "companion"}, "Odd Thing"],
            "groups": {"Odd Thing": "effect"},
            "imgsz": 1280, "conf": 0.3, "iou": 0.6,
            "region": "minimap", "crop": [0.85, 0.74, 1.0, 1.0]
        }))
        .unwrap();
        assert_eq!(s.classes[1].group, Group::Companion);
        assert_eq!(s.classes[2].group, Group::Effect);
        assert_eq!((s.imgsz, s.conf, s.iou), (Some(1280), Some(0.3), Some(0.6)));
        assert_eq!(s.crop, Some([0.85, 0.74, 1.0, 1.0]));
        assert!(s.minimap);
        assert_eq!(s.groups(), [Group::Minimap]);
    }

    #[test]
    fn bad_sidecars_are_refused() {
        assert!(Sidecar::parse(&json!([])).is_err());
        assert!(Sidecar::parse(&json!({"imgsz": 640})).is_err());
        assert!(Sidecar::parse(&json!(["a", 3])).is_err());
        assert!(Sidecar::parse(&json!({"classes": ["a"], "groups": {"a": "nope"}})).is_err());
        assert!(Sidecar::parse(&json!({"classes": ["a"], "crop": [0.5, 0.5, 0.2, 1.0]})).is_err());
        assert!(Sidecar::parse(&json!("champion")).is_err());
    }

    #[test]
    fn detections_become_named_objects_in_recording_pixels() {
        let side = Sidecar::parse(&json!({"classes": ["Samira", "minion_siege"]})).unwrap();
        let dets = vec![
            Det {
                xyxy: [10.0, 20.0, 30.0, 60.0],
                conf: 0.8123,
                cls: 1,
                team: None,
            },
            Det {
                xyxy: [0.0, 0.0, 1.0, 1.0],
                conf: 0.9,
                cls: 7,
                team: None,
            },
        ];
        let o = to_objects(&dets, &side, (100.0, 50.0), 2.0);
        assert_eq!(o.len(), 1, "a class the sidecar doesn't list is dropped");
        assert_eq!(o[0].name, "minion_siege");
        assert_eq!((o[0].group, o[0].kind), (Group::Minion, Group::Minion));
        assert_eq!(o[0].score, 0.812);
        assert_eq!(o[0].bbox, [220, 140, 260, 220]);
        let v = serde_json::to_value(&o[0]).unwrap();
        assert_eq!(v["group"], "minion");
        assert_eq!(v["box"], json!([220, 140, 260, 220]));
    }

    #[test]
    fn minimap_icons_go_to_the_minimap_layer_but_keep_their_kind() {
        let side =
            Sidecar::parse(&json!({"classes": ["Samira", "turret"], "region": "minimap"})).unwrap();
        let d = Det {
            xyxy: [1.0, 1.0, 5.0, 5.0],
            conf: 0.5,
            cls: 1,
            team: None,
        };
        let o = &to_objects(&[d], &side, (0.0, 0.0), 1.0)[0];
        assert_eq!((o.group, o.kind), (Group::Minimap, Group::Structure));
    }

    #[test]
    fn a_fractional_crop_in_frame_pixels() {
        assert_eq!(
            crop_px([0.85, 0.74, 1.0, 1.0], 1920, 1080),
            (1632, 799, 1920, 1080)
        );
    }

    #[test]
    fn champion_boxes_are_named_by_the_best_overlapping_champion_object() {
        let objs = vec![
            Obj {
                cls: 0,
                name: "Samira".into(),
                group: Group::Champion,
                kind: Group::Champion,
                score: 0.9,
                bbox: [20, 20, 40, 60],
            },
            Obj {
                cls: 1,
                name: "minion_melee".into(),
                group: Group::Minion,
                kind: Group::Minion,
                score: 0.9,
                bbox: [20, 20, 40, 60],
            },
        ];
        // boxes in analysed pixels; objects in recording pixels at scale 2
        let (vocab, l) = champion_logits(
            &objs,
            &[[10.0, 10.0, 20.0, 30.0], [100.0, 100.0, 120.0, 140.0]],
            2.0,
        );
        assert_eq!(vocab, ["Samira"]);
        assert_eq!(l[0], [0.9]);
        assert!(l[1][0].is_infinite());
    }

    /// The trial model from the Mac (tools/vision/models/dll_trial.onnx, champions by name on one
    /// game) on a frame of its own game: proves the plumbing, not accuracy.
    #[test]
    #[ignore = "needs tools/vision/models/dll_trial.onnx and tools/vision/testdata/dll_trial_frame.png"]
    fn the_trial_model_finds_samira_on_its_own_frame() {
        let tools = crate::engine::default_tools();
        let model = tools.join("vision/models/dll_trial.onnx");
        let mut det = ObjectDetector::load(&model, onnx::Prefer::Cpu, 2, 1280, 0.25).unwrap();
        assert_eq!(det.side.classes.len(), 112);
        let png = tools.join("vision/testdata/dll_trial_frame.png");
        let img = crate::pan::read_png_bgr(&png).unwrap();
        let objs = det.detect(&img, 1.0).unwrap();
        eprintln!("{objs:?}");
        let s = objs
            .iter()
            .find(|o| o.name == "Samira")
            .expect("Samira found");
        assert_eq!(s.group, Group::Champion);
        // the Mac's prediction for this frame: Samira at cx 0.4918 cy 0.4885 of 1280x720
        let cx = (s.bbox[0] + s.bbox[2]) as f64 / 2.0 / 1280.0;
        let cy = (s.bbox[1] + s.bbox[3]) as f64 / 2.0 / 720.0;
        assert!(
            (cx - 0.4918).abs() < 0.01 && (cy - 0.4885).abs() < 0.01,
            "{cx} {cy}"
        );
    }
}
