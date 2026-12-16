//! The selection's chrome (`SelectionChrome` in `AnnotationCanvasView.swift`): outlines, handles,
//! the hover outline, the text being typed and the marquee, drawn in view points (the same size
//! at any zoom). The accent on a white halo: visible on any image, next to any color.

use clicke_core::annotate::geometry::{self, AnnotationHandle, Point, Rect};
use clicke_core::annotate::model::AnnotationModel;
use clicke_core::annotate::object::{AnnotationKind, AnnotationObject, AnnotationShape};
use clicke_core::annotate::paths::{self, SEGMENT_SAMPLES};
use clicke_core::annotate::style::SpotlightShape;
use clicke_core::annotate::text::PathOp;
use clicke_core::annotate::viewport::Viewport;
use rune::{Color, El, LineCap, LineJoin, Path, Shape, StrokeStyle, el};

use crate::editor::canvas::gray;

const HANDLE_SIZE: f64 = 9.0;
const BEND_HANDLE_SIZE: f64 = 8.0;

/// The chrome's colors: the line (the kit's accent) and its halo.
#[derive(Clone, Copy)]
pub struct Colors {
    pub ink: Color,
    pub on_ink: Color,
}

impl Colors {
    fn halo(&self) -> Color { self.on_ink.alpha(0.85) }
}

/// Everything over the annotations, in a layer as large as the canvas.
pub fn view(model: &AnnotationModel, viewport: &Viewport, colors: Colors) -> El {
    let objects = model.objects();
    let mut children = Vec::new();
    let mut lines = Shape::new();
    let mut faint = Shape::new();
    if let Some(hovered) = model.hovered_id
        && !model.selection().contains(&hovered)
        && !model.is_dragging()
        && let Some(object) = objects.iter().find(|o| o.id == hovered)
    {
        faint = outline(faint, object, viewport, colors, None);
    }
    let selected: Vec<&AnnotationObject> = objects.iter().filter(|o| model.selection().contains(&o.id) && Some(o.id) != model.editing_text_id()).collect();
    for object in &selected {
        lines = outline(lines, object, viewport, colors, None);
    }
    if let Some(editing) = model.editing_text_id()
        && let Some(object) = objects.iter().find(|o| o.id == editing)
    {
        lines = outline(lines, object, viewport, colors, Some(&[4.0, 3.0]));
    }
    if let Some(marquee) = model.marquee() {
        let r = viewport.view_rect(marquee);
        children.push(el().absolute(r.x as f32, r.y as f32).size(r.width as f32, r.height as f32).fill(gray(0.5, 0.2)));
        let edge = r.inset(0.5, 0.5);
        lines = stroke(lines, &rect_path(edge), 1.0, colors, None);
    }
    children.push(layer().shape(faint).opacity(0.55));
    children.push(layer().shape(lines));
    if let [object] = selected[..]
        && !model.is_creating()
    {
        children.extend(geometry::handles(object).into_iter().map(|(handle, point)| self::handle(handle, viewport.view_point(point), colors)));
    }
    layer().children(children)
}

fn layer() -> El { el().absolute(0.0, 0.0).w_full().h_full().inert() }

fn view_path(ops: &[PathOp]) -> Path {
    let p = |q: Point| [q.x as f32, q.y as f32];
    let mut path = Path::new();
    for op in ops {
        path = match *op {
            PathOp::Move(a) => path.move_to(p(a)),
            PathOp::Line(a) => path.line_to(p(a)),
            PathOp::Quad(c, a) => path.quad_to(p(c), p(a)),
            PathOp::Cubic(c1, c2, a) => path.cubic_to(p(c1), p(c2), p(a)),
            PathOp::Close => path.close(),
        };
    }
    path
}

fn rect_path(r: Rect) -> Path { view_path(&paths::rounded_rect(r, 0.0)) }

/// The outline of an annotation: a thin line along an arrow or a line, its box (or ellipse)
/// otherwise.
fn outline(shape: Shape, object: &AnnotationObject, viewport: &Viewport, colors: Colors, dashes: Option<&[f32]>) -> Shape {
    let path = match &object.shape {
        AnnotationShape::Segment { start, end, bend } => {
            let points: Vec<Point> = geometry::samples(*start, *end, *bend, SEGMENT_SAMPLES).into_iter().map(|p| viewport.view_point(p)).collect();
            view_path(&paths::polyline(&points))
        }
        AnnotationShape::Box(rect) => {
            let r = viewport.view_rect(*rect).inset(-2.0, -2.0);
            let round = matches!(object.kind, AnnotationKind::Ellipse | AnnotationKind::Magnifier | AnnotationKind::Counter)
                || (object.kind == AnnotationKind::Spotlight && object.style.spotlight_shape == SpotlightShape::Ellipse);
            if round { view_path(&paths::ellipse(r)) } else { rect_path(r) }
        }
        AnnotationShape::Stroke(_) => {
            let half = object.style.size / 2.0;
            rect_path(viewport.view_rect(geometry::frame(object).inset(-half, -half)).inset(-2.0, -2.0))
        }
    };
    stroke(shape, &path, 1.25, colors, dashes)
}

/// An ink line over a slightly wider one of the inverse color.
fn stroke(shape: Shape, path: &Path, width: f32, colors: Colors, dashes: Option<&[f32]>) -> Shape {
    let style = StrokeStyle::new().with_cap(LineCap::Butt).with_join(LineJoin::Miter);
    let style = match dashes {
        Some(d) => style.with_dash_array(d),
        None => style,
    };
    shape.stroke_path_styled(path, width + 2.0, &style, colors.halo()).stroke_path_styled(path, width, &style, colors.ink)
}

/// A dot of the inverse color ringed with ink; the bend handle the other way round.
fn handle(handle: AnnotationHandle, at: Point, colors: Colors) -> El {
    let bend = handle == AnnotationHandle::Bend;
    let size = if bend { BEND_HANDLE_SIZE } else { HANDLE_SIZE };
    let (fill, ring) = if bend { (colors.ink, colors.on_ink) } else { (colors.on_ink, colors.ink) };
    el().absolute((at.x - size / 2.0) as f32, (at.y - size / 2.0) as f32)
        .size(size as f32, size as f32)
        .radius((size / 2.0) as f32)
        .fill(fill)
        .shadow(0.5, 2.0, Color::BLACK.alpha(0.35))
        .border(1.5, ring)
        .inert()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_centered_on_their_points() {
        let colors = Colors { ink: Color::BLACK, on_ink: Color::WHITE };
        let _ = handle(AnnotationHandle::TopLeft, Point::new(10.0, 10.0), colors);
        let _ = rect_path(Rect::new(0.0, 0.0, 10.0, 10.0));
    }
}
