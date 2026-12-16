//! The canvas gestures of [`AnnotationModel`]: pressing, dragging and releasing the pointer,
//! drawing new annotations, moving and resizing them, the marquee.

use std::collections::{HashMap, HashSet};

use super::geometry::{self, Point, Rect};
use super::highlighter;
use super::model::{AnnotationModel, Creation, Drag, Marquee, Modifiers, Move, PointerResult, Resize, default_bend};
use super::object::{AnnotationId, AnnotationKind, AnnotationObject, AnnotationShape};
use super::style::ArrowStyle;
use super::text::TextLayout;
use super::tool::AnnotationTool;

impl AnnotationModel {
    // MARK: Pointer

    /// A press on the canvas, in image points.
    pub fn pointer_down(&mut self, point: Point, modifiers: Modifiers, click_count: u32) -> PointerResult {
        if self.editing_text_id.is_some() {
            self.end_text_editing();
            return PointerResult::None;
        }
        self.flush_pending_commit();
        self.cancel_drag();

        // A handle of the selected annotation.
        if let Some(selected) = self.single_selection().cloned()
            && let Some(handle) = geometry::handle_at(&selected, point, self.metrics.handle_radius)
        {
            self.history.begin(&self.document.objects);
            self.drag = Some(Drag::Resizing(Resize { id: selected.id, handle, original: selected }));
            return PointerResult::None;
        }

        // An annotation: select it (whatever the tool), then move it.
        if let Some(hit) = geometry::topmost(&self.document.objects, point, self.metrics.tolerance).cloned() {
            if click_count >= 2 && hit.kind == AnnotationKind::Text {
                self.begin_text_editing(hit.id);
                return PointerResult::EditText(hit.id);
            }
            if modifiers.shift {
                let mut selection = self.selection.clone();
                if selection.remove(&hit.id) {
                    self.set_selection(selection);
                    return PointerResult::None;
                }
                selection.insert(hit.id);
                self.set_selection(selection);
            } else if !self.selection.contains(&hit.id) {
                self.set_selection(HashSet::from([hit.id]));
            }
            self.history.begin(&self.document.objects);
            let originals = self.selected_objects().into_iter().map(|o| (o.id, o)).collect();
            let mut movement = Move { start: point, originals, duplicates: modifiers.option, has_moved: false, edits_on_click: None };
            // With the Text tool, a click on a text (without dragging it) edits it.
            if self.tool == AnnotationTool::Text && hit.kind == AnnotationKind::Text && modifiers.is_empty() {
                movement.edits_on_click = Some(hit.id);
            }
            self.drag = Some(Drag::Moving(movement));
            return PointerResult::None;
        }

        // Empty space.
        match self.tool {
            AnnotationTool::Select => {
                let initial = if modifiers.shift { self.selection.clone() } else { HashSet::new() };
                if !modifiers.shift {
                    self.set_selection(HashSet::new());
                }
                self.drag = Some(Drag::Marquee(Marquee { start: point, current: point, initial }));
                PointerResult::None
            }
            AnnotationTool::Text => {
                self.set_selection(HashSet::new());
                PointerResult::EditText(self.add_text(point, ""))
            }
            AnnotationTool::Counter => {
                self.set_selection(HashSet::new());
                self.history.begin(&self.document.objects);
                let style = self.drawing_style(AnnotationTool::Counter);
                let d = style.size;
                let mut counter = AnnotationObject::new(AnnotationKind::Counter, AnnotationShape::Box(Rect::new(point.x - d / 2.0, point.y - d / 2.0, d, d)), style);
                counter.number = self.document.next_counter_number();
                let mut copy = self.document.clone();
                copy.add(counter.clone());
                self.set_objects(copy.objects);
                self.set_selection(HashSet::from([counter.id]));
                // Dragging right away moves the new counter.
                let originals = HashMap::from([(counter.id, counter)]);
                self.drag = Some(Drag::Moving(Move { start: point, originals, duplicates: false, has_moved: true, edits_on_click: None }));
                PointerResult::None
            }
            tool => {
                self.set_selection(HashSet::new());
                self.history.begin(&self.document.objects);
                let curves = tool == AnnotationTool::Arrow && self.drawing_style(AnnotationTool::Arrow).arrow_style == ArrowStyle::Curved;
                self.drag = Some(Drag::Creating(Creation {
                    id: AnnotationId::random(),
                    tool,
                    anchor: point,
                    current: point,
                    last: point,
                    points: vec![point],
                    modifiers: Modifiers::NONE,
                    curves,
                    is_started: false,
                }));
                PointerResult::None
            }
        }
    }

    /// The pointer moved with the button down.
    pub fn pointer_dragged(&mut self, point: Point, modifiers: Modifiers) {
        let Some(drag) = self.drag.clone() else { return };
        match drag {
            Drag::Moving(mut movement) => {
                let mut delta = [point.x - movement.start.x, point.y - movement.start.y];
                if !movement.has_moved {
                    if delta[0].hypot(delta[1]) < self.metrics.drag_threshold {
                        return;
                    }
                    movement.has_moved = true;
                    if movement.duplicates {
                        // Option-drag: the copies move, the originals stay.
                        let mut copy = self.document.clone();
                        let originals: Vec<AnnotationObject> = self.document.objects.iter().filter(|o| movement.originals.contains_key(&o.id)).cloned().collect();
                        let copies = copy.insert_copies(&originals, [0.0, 0.0]);
                        self.set_objects(copy.objects);
                        self.set_selection(copies.into_iter().collect());
                        movement.originals = self.selected_objects().into_iter().map(|o| (o.id, o)).collect();
                    }
                }
                if modifiers.shift {
                    // Along an axis or a diagonal.
                    let snapped = geometry::snapped_angle(Point::ZERO, Point::new(delta[0], delta[1]));
                    delta = [snapped.x, snapped.y];
                }
                let mut copy = self.document.clone();
                for (id, original) in &movement.originals {
                    let mut moved = geometry::translated(original, delta);
                    moved.id = *id;
                    copy.update(moved);
                }
                self.set_objects(copy.objects);
                self.drag = Some(Drag::Moving(movement));
            }
            Drag::Resizing(resize) => {
                let mut object = geometry::resized(&resize.original, resize.handle, point, modifiers.shift, modifiers.option);
                if object.kind == AnnotationKind::Text {
                    object = resized_text(&resize.original, &object);
                }
                let mut copy = self.document.clone();
                copy.update(object);
                self.set_objects(copy.objects);
            }
            Drag::Marquee(mut marquee) => {
                marquee.current = point;
                let rect = geometry::rect_from(marquee.start, point, false, false);
                self.marquee = Some(rect);
                let mut selection = marquee.initial.clone();
                selection.extend(geometry::objects_intersecting(&self.document.objects, rect));
                self.set_selection(selection);
                self.drag = Some(Drag::Marquee(marquee));
            }
            Drag::Creating(mut creation) => {
                if self.is_space_down {
                    // Space held: the shape moves instead of growing.
                    let delta = [point.x - creation.last.x, point.y - creation.last.y];
                    creation.anchor = creation.anchor.offset(delta);
                    creation.current = creation.current.offset(delta);
                    creation.points = creation.points.iter().map(|p| p.offset(delta)).collect();
                } else {
                    creation.current = point;
                    if creation.points.last().is_some_and(|last| point.distance(*last) >= self.metrics.points_per_screen_point * 1.2) {
                        creation.points.push(point);
                    }
                }
                creation.last = point;
                creation.modifiers = modifiers;
                if !creation.is_started {
                    if creation.current.distance(creation.anchor) < self.metrics.drag_threshold {
                        self.drag = Some(Drag::Creating(creation));
                        return;
                    }
                    creation.is_started = true;
                }
                self.drag = Some(Drag::Creating(creation.clone()));
                self.apply_creation(&creation);
            }
        }
    }

    /// The button went up.
    pub fn pointer_up(&mut self, _point: Point, _modifiers: Modifiers) {
        let Some(drag) = self.drag.take() else { return };
        self.marquee = None;
        match drag {
            Drag::Creating(creation) => self.finish_creation(&creation),
            Drag::Moving(movement) => {
                if !movement.has_moved
                    && let Some(text) = movement.edits_on_click
                {
                    self.commit();
                    self.begin_text_editing(text);
                    return;
                }
            }
            Drag::Resizing(_) | Drag::Marquee(_) => {}
        }
        self.commit();
    }

    /// Shift or Option changed during a gesture: it's applied again at once.
    pub fn modifiers_changed(&mut self, modifiers: Modifiers) {
        if let Some(Drag::Creating(creation)) = &self.drag {
            let last = creation.last;
            self.pointer_dragged(last, modifiers);
        }
    }

    /// Space pressed or released (it moves the shape being drawn).
    pub fn set_space_down(&mut self, down: bool) { self.is_space_down = down; }

    /// Whether a shape is being drawn (Space then moves it rather than panning).
    pub fn is_creating(&self) -> bool { matches!(self.drag, Some(Drag::Creating(_))) }

    pub fn is_dragging(&self) -> bool { self.drag.is_some() }

    /// Esc: cancels the gesture, ends typing, or deselects. `false` when there was nothing to do.
    pub fn cancel(&mut self) -> bool {
        if self.drag.is_some() {
            self.cancel_drag();
            return true;
        }
        if self.editing_text_id.is_some() {
            self.end_text_editing();
            return true;
        }
        if !self.selection.is_empty() {
            self.set_selection(HashSet::new());
            return true;
        }
        false
    }

    /// Drops the gesture in progress and puts things back.
    pub(super) fn cancel_drag(&mut self) {
        if self.drag.take().is_none() {
            return;
        }
        self.marquee = None;
        if let Some(before) = self.history.cancel() {
            self.set_objects(before);
        }
    }

    // MARK: Creating

    /// Adds a text annotation whose first line is centered on `point`, ready to type.
    pub fn add_text(&mut self, point: Point, text: &str) -> AnnotationId {
        let style = self.drawing_style(AnnotationTool::Text);
        let layout = TextLayout::make(text, &style);
        let origin = Point::new(point.x - layout.text_origin.x, point.y - layout.text_origin.y - layout.line_height / 2.0);
        let mut object = AnnotationObject::new(AnnotationKind::Text, AnnotationShape::Box(Rect::new(origin.x, origin.y, layout.size[0], layout.size[1])), style);
        object.text = text.to_string();
        let id = object.id;
        self.flush_pending_commit();
        self.history.begin(&self.document.objects);
        let mut copy = self.document.clone();
        copy.add(object);
        self.set_objects(copy.objects);
        self.editing_text_id = Some(id);
        self.set_selection(HashSet::from([id]));
        id
    }

    /// The annotation a drag is drawing, at its current size.
    fn apply_creation(&mut self, creation: &Creation) {
        let Some(kind) = creation.tool.kind() else { return };
        let shape = shape_for(creation, kind);
        let mut copy = self.document.clone();
        match copy.index(creation.id) {
            Some(index) => copy.objects[index].shape = shape,
            None => {
                let mut object = AnnotationObject::new(kind, shape, self.drawing_style(creation.tool));
                object.id = creation.id;
                copy.add(object);
            }
        }
        self.set_objects(copy.objects);
    }

    fn finish_creation(&mut self, creation: &Creation) {
        let object = self.document.object(creation.id).cloned().filter(|_| creation.is_started);
        let Some(mut object) = object else {
            // A click without a drag: a magnifier still appears, at its default size.
            if creation.tool == AnnotationTool::Magnifier {
                self.add_default_magnifier(creation.anchor);
            }
            return;
        };
        let remove = |model: &mut AnnotationModel, id| {
            let mut copy = model.document.clone();
            copy.remove(&HashSet::from([id]));
            model.set_objects(copy.objects);
        };
        match &object.shape {
            AnnotationShape::Stroke(points) => {
                if object.kind == AnnotationKind::Highlighter
                    && let Some((snapped, size)) = highlighter::snap(points, object.style.size, &self.text_lines)
                {
                    // Sized to the text it highlights.
                    object.shape = AnnotationShape::Stroke(snapped);
                    object.style.size = size;
                } else {
                    // Auto-smoothing: drop jitter; the renderer draws a smooth curve through the rest.
                    object.shape = AnnotationShape::Stroke(geometry::simplified(points, (self.metrics.points_per_screen_point * 0.8).max(0.3)));
                }
            }
            AnnotationShape::Segment { start, end, .. } => {
                if start.distance(*end) < self.metrics.drag_threshold {
                    return remove(self, object.id);
                }
            }
            AnnotationShape::Box(rect) => {
                if rect.width < 1.0 || rect.height < 1.0 {
                    return remove(self, object.id);
                }
            }
        }
        let id = object.id;
        let mut copy = self.document.clone();
        copy.update(object);
        self.set_objects(copy.objects);
        self.set_selection(HashSet::from([id]));
    }

    fn add_default_magnifier(&mut self, point: Point) {
        let d = 120.0 * self.style_unit;
        let object = AnnotationObject::new(
            AnnotationKind::Magnifier,
            AnnotationShape::Box(Rect::new(point.x - d / 2.0, point.y - d / 2.0, d, d)),
            self.drawing_style(AnnotationTool::Magnifier),
        );
        let id = object.id;
        let mut copy = self.document.clone();
        copy.add(object);
        self.set_objects(copy.objects);
        self.set_selection(HashSet::from([id]));
    }
}

/// The shape of the annotation being drawn.
pub fn shape_for(creation: &Creation, kind: AnnotationKind) -> AnnotationShape {
    let (shift, option) = (creation.modifiers.shift, creation.modifiers.option);
    match kind {
        AnnotationKind::Arrow | AnnotationKind::Line => {
            let end = if shift { geometry::snapped_angle(creation.anchor, creation.current) } else { creation.current };
            let bend = if kind == AnnotationKind::Arrow && creation.curves { default_bend(creation.anchor, end) } else { 0.0 };
            AnnotationShape::Segment { start: creation.anchor, end, bend }
        }
        AnnotationKind::Pen | AnnotationKind::Highlighter => {
            if shift {
                // A straight stroke.
                return AnnotationShape::Stroke(vec![creation.anchor, geometry::snapped_angle(creation.anchor, creation.current)]);
            }
            AnnotationShape::Stroke(creation.points.clone())
        }
        // A loupe grows from its center.
        AnnotationKind::Magnifier => AnnotationShape::Box(geometry::rect_from(creation.anchor, creation.current, true, !option)),
        _ => AnnotationShape::Box(geometry::rect_from(creation.anchor, creation.current, shift, option)),
    }
}

/// A text annotation resized by a corner: its font scales, the opposite corner stays.
pub fn resized_text(original: &AnnotationObject, resized: &AnnotationObject) -> AnnotationObject {
    let (AnnotationShape::Box(before), AnnotationShape::Box(after)) = (&original.shape, &resized.shape) else { return original.clone() };
    if before.height <= 0.0 {
        return original.clone();
    }
    let mut object = original.clone();
    let scale = after.height / before.height;
    object.style.size = (original.style.size * scale).clamp(6.0, 400.0);
    let size = TextLayout::make(&object.text, &object.style).size;
    // Keep the corner that didn't move.
    let x = if (after.min_x() - before.min_x()).abs() < (after.max_x() - before.max_x()).abs() { after.min_x() } else { after.max_x() - size[0] };
    let y = if (after.min_y() - before.min_y()).abs() < (after.max_y() - before.max_y()).abs() { after.min_y() } else { after.max_y() - size[1] };
    object.shape = AnnotationShape::Box(Rect::new(x, y, size[0], size[1]));
    object
}
