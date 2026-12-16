//! Annotations and their document (`AnnotationObject.swift`, `AnnotationDocument+Editing.swift`):
//! kinds, shapes, objects, the paint layers, and the document's editing operations (counters
//! renumbered, copies, moves, Arrange).

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::geometry::{self, Point, Rect};
use super::style::{AnnotationFill, AnnotationStyle, CensorMode};
use super::{json_f64, json_str, random_seed, random_u64};

// MARK: - Kind

/// What an annotation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnotationKind {
    Arrow,
    Line,
    Rectangle,
    Ellipse,
    Text,
    Highlighter,
    Counter,
    Spotlight,
    Censor,
    Pen,
    Magnifier,
}

impl AnnotationKind {
    pub const ALL: [AnnotationKind; 11] = [
        AnnotationKind::Arrow,
        AnnotationKind::Line,
        AnnotationKind::Rectangle,
        AnnotationKind::Ellipse,
        AnnotationKind::Text,
        AnnotationKind::Highlighter,
        AnnotationKind::Counter,
        AnnotationKind::Spotlight,
        AnnotationKind::Censor,
        AnnotationKind::Pen,
        AnnotationKind::Magnifier,
    ];

    pub fn raw(self) -> &'static str {
        ["arrow", "line", "rectangle", "ellipse", "text", "highlighter", "counter", "spotlight", "censor", "pen", "magnifier"][self as usize]
    }

    pub fn from_raw(raw: &str) -> Option<AnnotationKind> { Self::ALL.into_iter().find(|k| k.raw() == raw) }

    /// "Arrow", "Text"… for VoiceOver and menus (English source text).
    pub fn title(self) -> &'static str {
        ["Arrow", "Line", "Rectangle", "Ellipse", "Text", "Highlight", "Step", "Spotlight", "Hidden Area", "Drawing", "Magnifier"][self as usize]
    }

    /// When the renderer paints it.
    pub fn paint_layer(self) -> PaintLayer {
        match self {
            AnnotationKind::Censor => PaintLayer::HiddenAreas,
            AnnotationKind::Spotlight => PaintLayer::Spotlights,
            _ => PaintLayer::Annotations,
        }
    }
}

/// Hidden areas are painted first (they replace the pixels underneath), then the spotlights'
/// dimming (all at once), then every other annotation, back to front. The stacking order only
/// matters among annotations of the same layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaintLayer {
    HiddenAreas,
    Spotlights,
    Annotations,
}

impl PaintLayer {
    pub const ALL: [PaintLayer; 3] = [PaintLayer::HiddenAreas, PaintLayer::Spotlights, PaintLayer::Annotations];

    /// Whether the order of its annotations shows (spotlights dim all at once).
    pub fn is_stacked(self) -> bool { self != PaintLayer::Spotlights }
}

// MARK: - Shape

/// Where an annotation is, in image points with the origin at the top left.
#[derive(Clone, Debug, PartialEq)]
pub enum AnnotationShape {
    /// Arrows and lines. `bend` is how far the middle of the curve is from the middle of the
    /// straight segment, perpendicular to it (positive: to the left of start → end, y down).
    Segment { start: Point, end: Point, bend: f64 },
    /// Rectangles, ellipses, text, counters, spotlights, hidden areas, magnifiers.
    Box(Rect),
    /// Pen and highlighter strokes.
    Stroke(Vec<Point>),
}

impl Eq for AnnotationShape {}

impl std::hash::Hash for AnnotationShape {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut bits = |v: f64| state.write_u64(v.to_bits());
        match self {
            AnnotationShape::Segment { start, end, bend } => {
                for v in [0.0, start.x, start.y, end.x, end.y, *bend] {
                    bits(v);
                }
            }
            AnnotationShape::Box(r) => {
                for v in [1.0, r.x, r.y, r.width, r.height] {
                    bits(v);
                }
            }
            AnnotationShape::Stroke(points) => {
                bits(2.0);
                for p in points {
                    bits(p.x);
                    bits(p.y);
                }
            }
        }
    }
}

fn point_json(p: Point) -> Value { json!([p.x, p.y]) }

fn point_from(value: &Value) -> Option<Point> {
    let a = value.as_array()?;
    Some(Point::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
}

impl AnnotationShape {
    /// As Swift codes an enum with associated values: `{"segment":{"start":[x,y],…}}`,
    /// `{"box":{"_0":[[x,y],[w,h]]}}`, `{"stroke":{"_0":[[x,y],…]}}`.
    pub fn to_json(&self) -> Value {
        match self {
            AnnotationShape::Segment { start, end, bend } => json!({"segment": {"start": point_json(*start), "end": point_json(*end), "bend": bend}}),
            AnnotationShape::Box(r) => json!({"box": {"_0": [[r.x, r.y], [r.width, r.height]]}}),
            AnnotationShape::Stroke(points) => json!({"stroke": {"_0": points.iter().map(|p| point_json(*p)).collect::<Vec<_>>()}}),
        }
    }

    pub fn from_json(value: &Value) -> Option<AnnotationShape> {
        let c = value.as_object()?;
        if let Some(segment) = c.get("segment") {
            let s = segment.as_object()?;
            return Some(AnnotationShape::Segment { start: point_from(s.get("start")?)?, end: point_from(s.get("end")?)?, bend: json_f64(s.get("bend"))? });
        }
        if let Some(rect) = c.get("box") {
            let parts = rect.get("_0")?.as_array()?;
            let (origin, size) = (point_from(parts.first()?)?, point_from(parts.get(1)?)?);
            return Some(AnnotationShape::Box(Rect::new(origin.x, origin.y, size.x, size.y).standardized()));
        }
        let points = c.get("stroke")?.get("_0")?.as_array()?;
        points.iter().map(point_from).collect::<Option<Vec<_>>>().map(AnnotationShape::Stroke)
    }
}

// MARK: - Identifier

/// An annotation's identity: a UUID, coded as Foundation writes it (uppercase).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnnotationId(pub u128);

impl AnnotationId {
    /// A random (version 4) UUID.
    pub fn random() -> AnnotationId {
        let mut value = ((random_u64() as u128) << 64) | random_u64() as u128;
        value = (value & !(0xF << 76)) | (0x4 << 76);
        value = (value & !(0x3 << 62)) | (0x2 << 62);
        AnnotationId(value)
    }

    pub fn parse(text: &str) -> Option<AnnotationId> {
        let groups: Vec<&str> = text.split('-').collect();
        let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        if lengths != [8, 4, 4, 4, 12] {
            return None;
        }
        u128::from_str_radix(&groups.concat(), 16).ok().map(AnnotationId)
    }
}

impl std::fmt::Display for AnnotationId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hex = format!("{:032X}", self.0);
        write!(f, "{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
    }
}

// MARK: - Object

/// One annotation: a value, so the document, its undo history and the clipboard are plain data.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AnnotationObject {
    pub id: AnnotationId,
    pub kind: AnnotationKind,
    pub shape: AnnotationShape,
    pub style: AnnotationStyle,
    /// A text annotation's text.
    pub text: String,
    /// A counter's number, from 1.
    pub number: i64,
    /// Seeds the randomness of a pixelation or blur.
    pub seed: u64,
}

impl AnnotationObject {
    /// A new annotation with a new identity and seed.
    pub fn new(kind: AnnotationKind, shape: AnnotationShape, style: AnnotationStyle) -> AnnotationObject {
        AnnotationObject { id: AnnotationId::random(), kind, shape, style, text: String::new(), number: 0, seed: random_seed() }
    }

    /// The box of box-shaped annotations.
    pub fn rect(&self) -> Option<Rect> {
        match self.shape {
            AnnotationShape::Box(rect) => Some(rect),
            _ => None,
        }
    }

    /// What VoiceOver reads (English source text and its argument): "Arrow", ("Step %@", "3"),
    /// ("Text “%@”", text).
    pub fn accessibility_label(&self) -> (&'static str, Option<String>) {
        match self.kind {
            AnnotationKind::Counter => ("Step %@", Some(self.style.counter_style.label(self.number))),
            AnnotationKind::Text => ("Text “%@”", Some(self.text.clone())),
            AnnotationKind::Censor if self.style.censor_mode == CensorMode::Pixelate => ("Pixelated Area", None),
            AnnotationKind::Censor => ("Blurred Area", None),
            AnnotationKind::Rectangle if self.style.fill == AnnotationFill::Solid => ("Filled Rectangle", None),
            other => (other.title(), None),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id.to_string(),
            "kind": self.kind.raw(),
            "shape": self.shape.to_json(),
            "style": self.style.to_json(),
            "text": self.text,
            "number": self.number,
            "seed": self.seed,
        })
    }

    pub fn from_json(value: &Value) -> Option<AnnotationObject> {
        let c = value.as_object()?;
        Some(AnnotationObject {
            id: AnnotationId::parse(json_str(c.get("id"))?)?,
            kind: AnnotationKind::from_raw(json_str(c.get("kind"))?)?,
            shape: AnnotationShape::from_json(c.get("shape")?)?,
            style: AnnotationStyle::from_json(c.get("style")?)?,
            text: json_str(c.get("text"))?.to_string(),
            number: c.get("number")?.as_i64()?,
            seed: c.get("seed")?.as_u64()?,
        })
    }

    /// A list of annotations as JSON (the pasteboard's `com.clicke.annotations`).
    pub fn list_to_json(objects: &[AnnotationObject]) -> Vec<u8> {
        serde_json::to_vec(&Value::Array(objects.iter().map(AnnotationObject::to_json).collect())).unwrap_or_default()
    }

    pub fn list_from_json(data: &[u8]) -> Option<Vec<AnnotationObject>> {
        let value: Value = serde_json::from_slice(data).ok()?;
        value.as_array()?.iter().map(AnnotationObject::from_json).collect()
    }
}

// MARK: - Document

/// The annotations of one image: what is undone, copied, cached and rendered.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotationDocument {
    /// The image's size in points.
    pub canvas_size: [f64; 2],
    /// Back to front.
    pub objects: Vec<AnnotationObject>,
}

/// Where Arrange moves annotations in the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arrangement {
    Front,
    Forward,
    Backward,
    Back,
}

impl Arrangement {
    pub const ALL: [Arrangement; 4] = [Arrangement::Front, Arrangement::Forward, Arrangement::Backward, Arrangement::Back];

    pub fn title(self) -> &'static str { ["Bring to Front", "Bring Forward", "Send Backward", "Send to Back"][self as usize] }

    pub fn symbol(self) -> &'static str {
        [
            "square.3.layers.3d.top.filled",
            "square.2.layers.3d.top.filled",
            "square.2.layers.3d.bottom.filled",
            "square.3.layers.3d.bottom.filled",
        ][self as usize]
    }
}

impl AnnotationDocument {
    pub fn new(canvas_size: [f64; 2], objects: Vec<AnnotationObject>) -> AnnotationDocument { AnnotationDocument { canvas_size, objects } }

    pub fn canvas_rect(&self) -> Rect { Rect::new(0.0, 0.0, self.canvas_size[0], self.canvas_size[1]) }

    /// Multiplies the default sizes for large images, so a photo of 6000 points doesn't get
    /// hairline arrows. 1 for screenshots.
    pub fn style_unit(&self) -> f64 { style_unit(self.canvas_size) }

    pub fn index(&self, id: AnnotationId) -> Option<usize> { self.objects.iter().position(|o| o.id == id) }

    pub fn object(&self, id: AnnotationId) -> Option<&AnnotationObject> { self.objects.iter().find(|o| o.id == id) }

    /// Replaces the object with the same ID, if it's there.
    pub fn update(&mut self, object: AnnotationObject) {
        if let Some(index) = self.index(object.id) {
            self.objects[index] = object;
        }
    }

    pub fn to_json(&self) -> Value {
        json!({"canvasSize": [self.canvas_size[0], self.canvas_size[1]], "objects": self.objects.iter().map(AnnotationObject::to_json).collect::<Vec<_>>()})
    }

    pub fn from_json(value: &Value) -> Option<AnnotationDocument> {
        let size = point_from(value.get("canvasSize")?)?;
        let objects = value.get("objects")?.as_array()?.iter().map(AnnotationObject::from_json).collect::<Option<Vec<_>>>()?;
        Some(AnnotationDocument { canvas_size: [size.x, size.y], objects })
    }

    // MARK: Editing

    /// The number the next counter gets.
    pub fn next_counter_number(&self) -> i64 {
        self.objects.iter().filter(|o| o.kind == AnnotationKind::Counter).map(|o| o.number).max().unwrap_or(0) + 1
    }

    /// Adds `object` in front of the others.
    pub fn add(&mut self, object: AnnotationObject) { self.objects.push(object); }

    /// Removes the annotations; the remaining counters close the gap (1, 2, 4 → 1, 2, 3).
    pub fn remove(&mut self, ids: &HashSet<AnnotationId>) {
        let removed_counter = self.objects.iter().any(|o| ids.contains(&o.id) && o.kind == AnnotationKind::Counter);
        self.objects.retain(|o| !ids.contains(&o.id));
        if removed_counter {
            self.renumber_counters();
        }
    }

    /// Numbers the counters 1, 2, 3… keeping their order (by number, then front-most last).
    pub fn renumber_counters(&mut self) {
        let mut order: Vec<usize> = (0..self.objects.len()).filter(|&i| self.objects[i].kind == AnnotationKind::Counter).collect();
        order.sort_by_key(|&i| (self.objects[i].number, i));
        for (rank, index) in order.into_iter().enumerate() {
            self.objects[index].number = rank as i64 + 1;
        }
    }

    /// Copies of the annotations, moved by `offset`, in front of everything. Returns the
    /// copies' IDs, in stacking order.
    pub fn duplicate(&mut self, ids: &HashSet<AnnotationId>, offset: [f64; 2]) -> Vec<AnnotationId> {
        let originals: Vec<AnnotationObject> = self.objects.iter().filter(|o| ids.contains(&o.id)).cloned().collect();
        self.insert_copies(&originals, offset)
    }

    /// Inserts copies of `originals` (from the clipboard or a duplicate) in front of everything:
    /// new IDs and seeds; copied counters take the next numbers, in the order of their own.
    pub fn insert_copies(&mut self, originals: &[AnnotationObject], offset: [f64; 2]) -> Vec<AnnotationId> {
        let first = self.next_counter_number();
        let mut counters: Vec<usize> = (0..originals.len()).filter(|&i| originals[i].kind == AnnotationKind::Counter).collect();
        counters.sort_by_key(|&i| (originals[i].number, i));
        let numbers: HashMap<usize, i64> = counters.into_iter().enumerate().map(|(rank, i)| (i, first + rank as i64)).collect();
        let mut ids = Vec::new();
        for (index, original) in originals.iter().enumerate() {
            let mut copy = geometry::translated(original, offset);
            copy.id = AnnotationId::random();
            copy.seed = random_seed();
            if let Some(number) = numbers.get(&index) {
                copy.number = *number;
            }
            ids.push(copy.id);
            self.objects.push(copy);
        }
        ids
    }

    /// Moves the annotations by `delta`.
    pub fn translate(&mut self, ids: &HashSet<AnnotationId>, delta: [f64; 2]) {
        for object in self.objects.iter_mut().filter(|o| ids.contains(&o.id)) {
            *object = geometry::translated(object, delta);
        }
    }

    /// Moves the annotations in the stack, among those painted in the same layer; their order
    /// among themselves is kept.
    pub fn arrange(&mut self, ids: &HashSet<AnnotationId>, arrangement: Arrangement) {
        if ids.is_empty() {
            return;
        }
        for layer in PaintLayer::ALL.into_iter().filter(|l| l.is_stacked()) {
            let positions: Vec<usize> = (0..self.objects.len()).filter(|&i| self.objects[i].kind.paint_layer() == layer).collect();
            let mut stack: Vec<AnnotationObject> = positions.iter().map(|&i| self.objects[i].clone()).collect();
            arrange_stack(&mut stack, ids, arrangement);
            for (position, object) in positions.into_iter().zip(stack) {
                self.objects[position] = object;
            }
        }
    }

    /// Whether Arrange can move the annotations that way (visibly).
    pub fn can_arrange(&self, ids: &HashSet<AnnotationId>, arrangement: Arrangement) -> bool {
        if ids.is_empty() {
            return false;
        }
        let mut copy = self.clone();
        copy.arrange(ids, arrangement);
        copy.objects.iter().map(|o| o.id).ne(self.objects.iter().map(|o| o.id))
    }
}

/// `AnnotationDocument::style_unit` for an image of `canvas_size` points.
pub fn style_unit(canvas_size: [f64; 2]) -> f64 {
    let short_side = canvas_size[0].min(canvas_size[1]);
    (short_side / 1200.0).round().max(1.0)
}

fn arrange_stack(stack: &mut Vec<AnnotationObject>, ids: &HashSet<AnnotationId>, arrangement: Arrangement) {
    match arrangement {
        Arrangement::Front => {
            let (moving, staying): (Vec<_>, Vec<_>) = stack.drain(..).partition(|o| ids.contains(&o.id));
            stack.extend(staying);
            stack.extend(moving);
        }
        Arrangement::Back => {
            let (moving, staying): (Vec<_>, Vec<_>) = stack.drain(..).partition(|o| ids.contains(&o.id));
            stack.extend(moving);
            stack.extend(staying);
        }
        Arrangement::Forward => {
            // From the front: each selected annotation swaps with the unselected one above it.
            let mut index = stack.len() as isize - 2;
            while index >= 0 {
                let i = index as usize;
                if ids.contains(&stack[i].id) && !ids.contains(&stack[i + 1].id) {
                    stack.swap(i, i + 1);
                }
                index -= 1;
            }
        }
        Arrangement::Backward => {
            for i in 1..stack.len() {
                if ids.contains(&stack[i].id) && !ids.contains(&stack[i - 1].id) {
                    stack.swap(i, i - 1);
                }
            }
        }
    }
}
