//! Trust-graph layout. Positions are computed once from pack data, not per frame.

use std::collections::BTreeMap;

use ljos_cli::{Persona, Trust};

/// Radius of a node disk in unit space (circle radius 1).
pub const NODE_R: f32 = 0.08;
/// Focus-ring width in unit space. Mapped to pixels with the layout scale.
pub const FOCUS_RING_W: f32 = 0.035;

/// One vertex: a persona and/or a trust endpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphNode {
    pub name: String,
    /// `None` when the pack has no persona of this name (hollow disk).
    pub anchor: Option<f64>,
    /// Unit-circle coordinates, origin at the centre, computed from the pack.
    pub x: f32,
    pub y: f32,
}

impl GraphNode {
    /// Stroke only, no fill. A missing persona, or an anchor that is not a
    /// finite number in `[0, 1]`. Clamping a non-finite anchor would paint a
    /// plain DeGroot voter (`anchor = 1`).
    #[must_use]
    pub fn hollow(&self) -> bool {
        self.anchor.and_then(anchor_in_unit).is_none()
    }
}

/// `Some` only for a finite anchor already in `[0, 1]`.
fn anchor_in_unit(anchor: f64) -> Option<f64> {
    if (0.0..=1.0).contains(&anchor) {
        Some(anchor)
    } else {
        None
    }
}

/// One directed trust edge. `from` / `to` index [`GraphLayout::nodes`].
#[derive(Debug, Clone, PartialEq)]
pub struct GraphEdge {
    pub from: usize,
    pub to: usize,
    pub weight: f64,
    pub about: Vec<String>,
}

/// Data-layer geometry. [`paint_ops`] only scales these points onto a frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GraphLayout {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

/// A draw instruction in pixel space. Tests inspect this; iced paints it.
#[derive(Debug, Clone, PartialEq)]
pub enum PaintOp {
    Edge {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        dashed: bool,
    },
    Node {
        at: (f32, f32),
        r: f32,
        hollow: bool,
    },
    Ring {
        at: (f32, f32),
        r: f32,
        width: f32,
    },
    Focus {
        at: (f32, f32),
        r: f32,
        width: f32,
    },
    Label {
        at: (f32, f32),
        text: String,
    },
}

impl GraphLayout {
    /// Empty graph: habitat down, or a pack with no personas and no trust.
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Nodes = personas ∪ trust endpoints. Edges = the trust rows.
    ///
    /// Positions sit on a circle sorted by name. That pass runs here, once,
    /// not inside a canvas `draw`.
    pub fn from_pack(personas: &[Persona], trust: &[Trust]) -> Self {
        let mut by_name: BTreeMap<String, Option<f64>> = BTreeMap::new();
        for p in personas {
            let name = p.name.trim();
            if name.is_empty() {
                continue;
            }
            by_name.insert(name.to_string(), anchor_in_unit(p.anchor));
        }
        for t in trust {
            for end in [t.from.trim(), t.to.trim()] {
                if end.is_empty() {
                    continue;
                }
                by_name.entry(end.to_string()).or_insert(None);
            }
        }
        let names: Vec<String> = by_name.keys().cloned().collect();
        let n = names.len();
        let nodes: Vec<GraphNode> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let (x, y) = unit_pos(i, n);
                GraphNode {
                    name: name.clone(),
                    anchor: by_name.get(name).copied().flatten(),
                    x,
                    y,
                }
            })
            .collect();
        let index: BTreeMap<&str, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.name.as_str(), i))
            .collect();
        let edges = trust
            .iter()
            .filter_map(|t| {
                let from = index.get(t.from.trim())?;
                let to = index.get(t.to.trim())?;
                Some(GraphEdge {
                    from: *from,
                    to: *to,
                    weight: t.weight,
                    about: t.about.clone(),
                })
            })
            .collect();
        Self { nodes, edges }
    }

    /// Stroke width in unit space. Heavier trust is a thicker line.
    /// A non-finite weight is the thin end, not a full-trust stroke.
    pub fn stroke_width(weight: f64) -> f32 {
        let w = if weight.is_finite() {
            weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        0.012 + 0.036 * w as f32
    }

    /// Extra radius in unit space. Stubborn personas (`anchor → 0`) get a
    /// wide ring; a plain DeGroot voter (`anchor = 1`) gets none.
    /// A non-finite anchor gets no ring.
    pub fn ring_extra(anchor: f64) -> f32 {
        if !anchor.is_finite() {
            return 0.0;
        }
        0.07 * (1.0 - anchor.clamp(0.0, 1.0)) as f32
    }

    /// Scoped `--about` rows are dashed; an unscoped row is solid.
    pub fn is_dashed(about: &[String]) -> bool {
        about.iter().any(|w| !w.trim().is_empty())
    }

    pub fn walk_next(&self, selected: usize) -> usize {
        let n = self.nodes.len();
        if n == 0 {
            0
        } else {
            selected.saturating_add(1) % n
        }
    }

    pub fn walk_prev(&self, selected: usize) -> usize {
        let n = self.nodes.len();
        if n == 0 {
            0
        } else {
            selected.checked_add(n - 1).unwrap_or(0) % n
        }
    }

    /// Keyboard readout for the selected node. Empty when the graph is empty.
    /// A missing persona (`anchor` is `None`) is `name  hollow` plus incident
    /// edges; it does not invent a DeGroot `anchor=1.00`.
    pub fn readout(&self, selected: usize) -> String {
        let Some(node) = self.nodes.get(selected) else {
            return String::new();
        };
        let head = match node.anchor.and_then(anchor_in_unit) {
            Some(a) => format!(
                "{}  anchor={:.2}  ring={:.2}",
                node.name,
                a,
                (1.0 - a).clamp(0.0, 1.0)
            ),
            None => format!("{}  hollow", node.name),
        };
        let mut lines = vec![head];
        let mut hidden = 0usize;
        for edge in &self.edges {
            let (arrow, other) = if edge.from == selected {
                ("→", edge.to)
            } else if edge.to == selected {
                ("←", edge.from)
            } else {
                continue;
            };
            let Some(name) = self.nodes.get(other).map(|n| n.name.as_str()) else {
                continue;
            };
            if lines.len() > MAX_INCIDENT {
                hidden += 1;
                continue;
            }
            lines.push(format!(
                "  {arrow} {name}  {}{}",
                weight_text(edge.weight),
                about_suffix(&edge.about)
            ));
        }
        if hidden > 0 {
            lines.push(format!("  ... {hidden} more"));
        }
        lines.join("\n")
    }

    /// Map unit positions onto a frame. Layout itself does not rerun.
    pub fn paint_ops(
        &self,
        selected: usize,
        focused: bool,
        width: f32,
        height: f32,
    ) -> Vec<PaintOp> {
        if self.nodes.is_empty()
            || !width.is_finite()
            || !height.is_finite()
            || width < 1.0
            || height < 1.0
        {
            return Vec::new();
        }
        let scale = FrameScale::new(width, height);
        if !(scale.s.is_finite() && scale.s > 0.0) {
            return Vec::new();
        }
        let mut ops = Vec::new();
        for edge in &self.edges {
            if edge.from == edge.to || !edge.weight.is_finite() {
                continue;
            }
            let (Some(a), Some(b)) = (self.nodes.get(edge.from), self.nodes.get(edge.to)) else {
                continue;
            };
            let from = scale.map(a.x, a.y);
            let to = scale.map(b.x, b.y);
            if !point_ok(from) || !point_ok(to) {
                continue;
            }
            ops.push(PaintOp::Edge {
                from,
                to,
                width: Self::stroke_width(edge.weight) * scale.s,
                dashed: Self::is_dashed(&edge.about),
            });
        }
        for (i, node) in self.nodes.iter().enumerate() {
            let at = scale.map(node.x, node.y);
            if !point_ok(at) {
                continue;
            }
            let r = NODE_R * scale.s;
            ops.push(PaintOp::Node {
                at,
                r,
                hollow: node.hollow(),
            });
            let extra = node
                .anchor
                .filter(|a| a.is_finite())
                .map(Self::ring_extra)
                .unwrap_or(0.0);
            if extra > 0.001 {
                ops.push(PaintOp::Ring {
                    at,
                    r: (NODE_R + extra) * scale.s,
                    width: (0.018 * scale.s).max(1.0),
                });
            }
            if focused && i == selected {
                let focus_r = (NODE_R + extra + FOCUS_RING_W) * scale.s;
                ops.push(PaintOp::Focus {
                    at,
                    r: focus_r,
                    width: (FOCUS_RING_W * scale.s).max(2.0),
                });
            }
            let label_y = at.1 + r + 4.0;
            if label_y >= 0.0 && label_y + LABEL_HEIGHT <= height {
                if let Some(text) = fit_label(&node.name, at.0, width) {
                    ops.push(PaintOp::Label {
                        at: (at.0, label_y),
                        text,
                    });
                }
            }
        }
        ops
    }
}

/// Incident rows kept on the keyboard readout. The rest is a count.
const MAX_INCIDENT: usize = 32;
/// Pixels kept under the frame edge for a label.
const LABEL_MARGIN: f32 = 28.0;
/// Approximate label advance, used only to keep glyphs inside the frame.
const LABEL_ADVANCE: f32 = 7.0;
const LABEL_HEIGHT: f32 = 16.0;

fn weight_text(weight: f64) -> String {
    if weight.is_finite() {
        format!("{weight:.3}")
    } else {
        "unreadable".into()
    }
}

fn point_ok(p: (f32, f32)) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

struct FrameScale {
    cx: f32,
    cy: f32,
    s: f32,
}

impl FrameScale {
    fn new(width: f32, height: f32) -> Self {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Self {
                cx: 0.0,
                cy: 0.0,
                s: 0.0,
            };
        }
        // Centreline of the focus ring, plus half its stroke, in unit space.
        let outer = 1.0 + NODE_R + GraphLayout::ring_extra(0.0) + FOCUS_RING_W * 1.5;
        let half = width.min(height) / 2.0;
        let s = ((half - LABEL_MARGIN).max(0.0) / outer).max(0.0);
        Self {
            cx: width / 2.0,
            cy: height / 2.0,
            s,
        }
    }

    fn map(&self, x: f32, y: f32) -> (f32, f32) {
        (self.cx + x * self.s, self.cy + y * self.s)
    }
}

fn unit_pos(i: usize, n: usize) -> (f32, f32) {
    match n {
        0 => (0.0, 0.0),
        1 => (0.0, 0.0),
        _ => {
            let angle =
                -std::f32::consts::FRAC_PI_2 + (i as f32) * 2.0 * std::f32::consts::PI / (n as f32);
            (angle.cos(), angle.sin())
        }
    }
}

fn about_suffix(about: &[String]) -> String {
    let words: Vec<&str> = about
        .iter()
        .map(|w| w.trim())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return String::new();
    }
    let joined = words.join(",");
    let joined = clip_chars(&joined, 48);
    format!("  {joined}")
}

fn clip_chars(s: &str, max: usize) -> String {
    let max = max.max(3);
    let mut out = String::new();
    for (n, c) in s.chars().enumerate() {
        if n >= max {
            let keep = max - 3;
            let mut clipped: String = out.chars().take(keep).collect();
            clipped.push_str("...");
            return clipped;
        }
        out.push(c);
    }
    out
}

/// Label centered on `at_x`, shortened so the glyphs stay inside the frame.
fn fit_label(name: &str, at_x: f32, frame_w: f32) -> Option<String> {
    if !at_x.is_finite() || !frame_w.is_finite() || frame_w <= 0.0 {
        return None;
    }
    let room = at_x.min((frame_w - at_x).max(0.0));
    let max_chars = ((room * 2.0) / LABEL_ADVANCE).floor().min(64.0);
    if !max_chars.is_finite() || max_chars < 1.0 {
        return None;
    }
    let max_chars = max_chars as usize;
    if name.chars().count() <= max_chars {
        Some(name.to_string())
    } else if max_chars <= 3 {
        None
    } else {
        Some(clip_chars(name, max_chars))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn persona(name: &str, anchor: f64) -> Persona {
        Persona {
            runner: None,
            name: name.into(),
            anchor,
            view: "view".into(),
            entities: vec![],
        }
    }

    fn trust(from: &str, to: &str, weight: f64, about: &[&str]) -> Trust {
        Trust {
            from: from.into(),
            to: to.into(),
            weight,
            about: about.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    #[test]
    fn empty_pack_is_empty_canvas() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(&[], &[]);
        assert!(g.is_empty());
        assert!(g.paint_ops(0, true, 400.0, 400.0).is_empty());
        assert!(g.readout(0).is_empty());
    }

    #[test]
    fn nodes_are_personas_union_trust_endpoints() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(
            &[persona("alpha", 0.2)],
            &[trust("alpha", "beta", 0.8, &[])],
        );
        let names: Vec<&str> = g.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["alpha", "beta"]);
        assert!(!g.nodes[0].hollow());
        assert!(g.nodes[1].hollow(), "missing persona is hollow");
        assert_eq!(g.nodes[1].anchor, None);
        assert_eq!(g.edges.len(), 1);
        assert_eq!(g.edges[0].from, 0);
        assert_eq!(g.edges[0].to, 1);
    }

    #[test]
    fn layout_is_independent_of_frame_size() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(
            &[persona("a", 0.0), persona("b", 1.0), persona("c", 0.5)],
            &[trust("a", "b", 1.0, &[])],
        );
        let a = g.nodes[0].x;
        let again = GraphLayout::from_pack(
            &[persona("a", 0.0), persona("b", 1.0), persona("c", 0.5)],
            &[trust("a", "b", 1.0, &[])],
        );
        assert_eq!(again.nodes[0].x, a);
        let small = g.paint_ops(0, true, 200.0, 200.0);
        let large = g.paint_ops(0, true, 800.0, 800.0);
        let small_nodes: Vec<(f32, f32)> = small
            .iter()
            .filter_map(|op| match op {
                PaintOp::Node { at, .. } => Some(*at),
                _ => None,
            })
            .collect();
        let large_nodes: Vec<(f32, f32)> = large
            .iter()
            .filter_map(|op| match op {
                PaintOp::Node { at, .. } => Some(*at),
                _ => None,
            })
            .collect();
        assert_eq!(small_nodes.len(), 3);
        assert_eq!(large_nodes.len(), 3);
        // Same unit layout: large is a uniform scale about its own centre.
        let s_cx = 100.0;
        let l_cx = 400.0;
        let s_s = FrameScale::new(200.0, 200.0).s;
        let l_s = FrameScale::new(800.0, 800.0).s;
        let ratio = l_s / s_s;
        for i in 0..3 {
            let dx_s = small_nodes[i].0 - s_cx;
            let dx_l = large_nodes[i].0 - l_cx;
            assert!((dx_l - dx_s * ratio).abs() < 0.05);
        }
    }

    #[test]
    fn stroke_grows_with_weight_ring_grows_as_anchor_falls() {
        let _process_read = ljos_test_boot::env_read_lock();
        assert!(GraphLayout::stroke_width(0.9) > GraphLayout::stroke_width(0.1));
        assert!(GraphLayout::ring_extra(0.0) > GraphLayout::ring_extra(0.5));
        assert_eq!(GraphLayout::ring_extra(1.0), 0.0);
        assert!(GraphLayout::is_dashed(&["hud".into()]));
        assert!(!GraphLayout::is_dashed(&[]));
        assert!(!GraphLayout::is_dashed(&[String::new()]));
    }

    #[test]
    fn paint_ops_mark_scoped_edges_dashed_and_focus_the_walk() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(
            &[persona("a", 0.0), persona("b", 1.0)],
            &[trust("a", "b", 0.9, &["hud"]), trust("b", "a", 0.2, &[])],
        );
        let ops = g.paint_ops(0, true, 400.0, 400.0);
        let edges: Vec<&PaintOp> = ops
            .iter()
            .filter(|op| matches!(op, PaintOp::Edge { .. }))
            .collect();
        assert_eq!(edges.len(), 2);
        let dashed = edges
            .iter()
            .filter(|op| matches!(op, PaintOp::Edge { dashed: true, .. }))
            .count();
        let solid = edges
            .iter()
            .filter(|op| matches!(op, PaintOp::Edge { dashed: false, .. }))
            .count();
        assert_eq!(dashed, 1);
        assert_eq!(solid, 1);
        let w_hi = edges
            .iter()
            .find_map(|op| match op {
                PaintOp::Edge {
                    width,
                    dashed: true,
                    ..
                } => Some(*width),
                _ => None,
            })
            .unwrap();
        let w_lo = edges
            .iter()
            .find_map(|op| match op {
                PaintOp::Edge {
                    width,
                    dashed: false,
                    ..
                } => Some(*width),
                _ => None,
            })
            .unwrap();
        assert!(w_hi > w_lo);
        assert!(ops.iter().any(|op| matches!(op, PaintOp::Focus { .. })));
        assert!(ops.iter().any(|op| matches!(op, PaintOp::Ring { .. })));
        let unfocused = g.paint_ops(0, false, 400.0, 400.0);
        assert!(!unfocused
            .iter()
            .any(|op| matches!(op, PaintOp::Focus { .. })));
    }

    #[test]
    fn keyboard_walk_wraps_and_readout_names_incident_edges() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(
            &[persona("a", 0.4), persona("b", 0.6)],
            &[trust("a", "b", 0.5, &["seat"])],
        );
        assert_eq!(g.walk_next(0), 1);
        assert_eq!(g.walk_next(1), 0);
        assert_eq!(g.walk_prev(0), 1);
        let text = g.readout(0);
        assert!(text.contains("a  anchor=0.40  ring=0.60"));
        assert!(text.contains("→ b"));
        assert!(text.contains("seat"));
    }

    #[test]
    fn missing_persona_is_hollow_disk() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(
            &[persona("alpha", 0.2)],
            &[trust("alpha", "beta", 0.8, &[])],
        );
        assert!(g.nodes[1].hollow());
        assert!(!g.nodes[0].hollow());
        let ops = g.paint_ops(0, true, 400.0, 400.0);
        let hollow = ops
            .iter()
            .filter(|op| matches!(op, PaintOp::Node { hollow: true, .. }))
            .count();
        let filled = ops
            .iter()
            .filter(|op| matches!(op, PaintOp::Node { hollow: false, .. }))
            .count();
        assert_eq!(hollow, 1);
        assert_eq!(filled, 1);
        let text = g.readout(1);
        assert_eq!(text.lines().next(), Some("beta  hollow"));
        assert!(
            !text.contains("anchor="),
            "hollow readout must not invent DeGroot"
        );
        assert!(text.contains("← alpha"));
    }

    #[test]
    fn habitat_down_must_not_invent_nodes() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::empty();
        assert!(g.nodes.is_empty());
        assert!(g.edges.is_empty());
        assert!(g.paint_ops(0, true, 800.0, 600.0).is_empty());
    }

    #[test]
    fn non_finite_anchor_stays_hollow() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(
            &[
                persona("inf", f64::INFINITY),
                persona("nan", f64::NAN),
                persona("over", 1.5),
                persona("under", -0.2),
                persona("voter", 1.0),
            ],
            &[trust("inf", "ghost", f64::INFINITY, &[])],
        );
        for name in ["inf", "nan", "over", "under", "ghost"] {
            let node = g.nodes.iter().find(|n| n.name == name).expect(name);
            assert!(node.hollow(), "{name}");
            assert_eq!(node.anchor, None, "{name}");
            let at = g.nodes.iter().position(|n| n.name == name).unwrap();
            let text = g.readout(at);
            assert!(text.contains("hollow"), "{text}");
            assert!(!text.contains("anchor="), "{text}");
            assert!(!text.contains("1.00"), "{text}");
        }
        let voter = g.nodes.iter().find(|n| n.name == "voter").unwrap();
        assert!(!voter.hollow());
        assert_eq!(voter.anchor, Some(1.0));
        let inf_at = g.nodes.iter().position(|n| n.name == "inf").unwrap();
        let text = g.readout(inf_at);
        let edge_line = text.lines().nth(1).expect("incident edge");
        assert!(edge_line.contains("unreadable"), "{edge_line}");
        assert!(!edge_line.contains("inf"), "{edge_line}");
        assert!(!edge_line.contains("1.000"), "{edge_line}");
        assert!(
            !g.paint_ops(inf_at, true, 400.0, 400.0)
                .iter()
                .any(|op| matches!(op, PaintOp::Edge { .. })),
            "a non-finite weight must not be drawn as a trust stroke"
        );
        assert!(GraphLayout::stroke_width(f64::INFINITY) < GraphLayout::stroke_width(0.5));
        assert_eq!(
            GraphLayout::stroke_width(f64::NAN),
            GraphLayout::stroke_width(0.0)
        );
        assert_eq!(GraphLayout::ring_extra(f64::INFINITY), 0.0);
        assert_eq!(GraphLayout::ring_extra(f64::NAN), 0.0);
    }

    #[test]
    fn corrupt_edge_index_does_not_panic() {
        let _process_read = ljos_test_boot::env_read_lock();
        let mut g = GraphLayout::from_pack(&[persona("a", 0.2)], &[]);
        g.edges.push(GraphEdge {
            from: 0,
            to: 9,
            weight: 0.4,
            about: vec![],
        });
        let text = g.readout(0);
        assert!(text.starts_with("a  anchor=0.20"));
        let _ops = g.paint_ops(0, true, 400.0, 400.0);
        assert!(g.readout(4).is_empty());
    }

    #[test]
    fn rings_and_labels_stay_inside_the_frame() {
        let _process_read = ljos_test_boot::env_read_lock();
        let g = GraphLayout::from_pack(
            &[
                persona("north", 0.0),
                persona("east-persona-with-a-very-long-name", 0.0),
                persona("south", 0.0),
                persona("west", 0.0),
            ],
            &[trust("north", "south", 0.4, &[])],
        );
        for (w, h) in [(200.0_f32, 200.0), (800.0, 640.0), (1100.0, 720.0)] {
            let ops = g.paint_ops(0, true, w, h);
            assert!(!ops.is_empty(), "{w}x{h}");
            for op in &ops {
                match op {
                    PaintOp::Node { at, r, hollow } => {
                        let pad = if *hollow { 0.75 } else { 0.0 };
                        assert!(disk_inside(*at, *r, pad, w, h), "{op:?} in {w}x{h}");
                    }
                    PaintOp::Ring { at, r, width } => {
                        assert!(disk_inside(*at, *r, width / 2.0, w, h), "{op:?} in {w}x{h}");
                    }
                    PaintOp::Focus { at, r, width } => {
                        assert!(disk_inside(*at, *r, width / 2.0, w, h), "{op:?} in {w}x{h}");
                    }
                    PaintOp::Edge { from, to, .. } => {
                        assert!(point_inside(*from, w, h) && point_inside(*to, w, h));
                    }
                    PaintOp::Label { at, text } => {
                        assert!(point_inside(*at, w, h), "{text} at {at:?}");
                        let half = text.chars().count() as f32 * LABEL_ADVANCE / 2.0;
                        assert!(at.0 - half >= -0.5 && at.0 + half <= w + 0.5, "{text}");
                        assert!(at.1 + LABEL_HEIGHT <= h + 0.5, "{text}");
                    }
                }
            }
        }
        assert!(g.paint_ops(0, true, f32::NAN, 400.0).is_empty());
        assert!(g.paint_ops(0, true, f32::INFINITY, 400.0).is_empty());
        assert!(g.paint_ops(0, true, 0.0, 400.0).is_empty());
    }

    fn disk_inside(at: (f32, f32), r: f32, pad: f32, w: f32, h: f32) -> bool {
        at.0.is_finite()
            && at.1.is_finite()
            && r.is_finite()
            && pad.is_finite()
            && at.0 - r - pad >= -0.5
            && at.0 + r + pad <= w + 0.5
            && at.1 - r - pad >= -0.5
            && at.1 + r + pad <= h + 0.5
    }

    fn point_inside(at: (f32, f32), w: f32, h: f32) -> bool {
        at.0.is_finite()
            && at.1.is_finite()
            && at.0 >= -0.5
            && at.0 <= w + 0.5
            && at.1 >= -0.5
            && at.1 <= h + 0.5
    }
}
