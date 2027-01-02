//! Die Bildfläche: Umrechnung zwischen Fenster und Bild, das Original und die
//! Objekte darüber.

use std::slice;
use std::sync::Arc;

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, DispatchPhase, ElementInputHandler, Entity,
    Hsla, IntoElement, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, RenderImage,
    Styled as _, WeakEntity, Window, canvas, outline, point, px, quad, size, white,
};
use gpui_component::ActiveTheme as _;
use image::imageops::crop_imm;
use image::{Frame, RgbaImage};

use super::tools::grips;
use super::{EditorWindow, cropping};
use crate::edit::{self, Object, PixelRect, Rect, Shape};
use crate::platform::draw::{self, MAX_TEXTURE};
use crate::ui::thumb_cache::to_render;

/// Stufen für ⌘+ und ⌘−, 1 ist ein Bildpixel je Gerätepixel.
const ZOOMS: [f64; 9] = [0.1, 0.25, 0.5, 0.75, 1., 1.5, 2., 4., 8.];
/// So viele Gerätepixel reicht das Bild eines Objekts über den sichtbaren Bereich
/// hinaus. Erst danach zeichnet Scrollen es neu.
const MARGIN: i64 = 512;
/// So viele Fensterpunkte bleiben rund um das Bild frei, damit Griffe an seinem Rand
/// erreichbar sind.
const PADDING: f64 = 16.;
/// Kantenlänge eines Griffs.
const HANDLE: Pixels = px(8.);

/// Rechteck in Gerätepixeln, `x1` und `y1` gehören nicht mehr dazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Area {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

impl Area {
    /// Die Gerätepixel, die `rect` berührt.
    fn touched(rect: Rect, zoom: f64) -> Area {
        Area {
            x0: (rect.x * zoom).floor() as i64,
            y0: (rect.y * zoom).floor() as i64,
            x1: ((rect.x + rect.w) * zoom).ceil() as i64,
            y1: ((rect.y + rect.h) * zoom).ceil() as i64,
        }
    }

    /// Ganze Bildpixel auf die nächsten Gerätepixel gerundet, nie leer. Zwei
    /// Nachbarn haben so dieselbe Kante.
    fn rounded(rect: PixelRect, zoom: f64) -> Area {
        let side = |start: u32, length: u32| {
            let from = (f64::from(start) * zoom).round() as i64;
            let to = ((f64::from(start) + f64::from(length)) * zoom).round() as i64;
            (from, to.max(from + 1))
        };
        let ((x0, x1), (y0, y1)) = (side(rect.x, rect.w), side(rect.y, rect.h));
        Area { x0, y0, x1, y1 }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub(super) fn contains(&self, other: &Area) -> bool {
        self.intersect(other) == *other
    }

    pub(super) fn intersect(&self, other: &Area) -> Area {
        Area {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }

    fn moved(&self, (x, y): (i64, i64)) -> Area {
        Area {
            x0: self.x0.saturating_add(x),
            y0: self.y0.saturating_add(y),
            x1: self.x1.saturating_add(x),
            y1: self.y1.saturating_add(y),
        }
    }

    fn to_image(self, zoom: f64) -> Rect {
        Rect {
            x: self.x0 as f64 / zoom,
            y: self.y0 as f64 / zoom,
            w: (self.x1 - self.x0) as f64 / zoom,
            h: (self.y1 - self.y0) as f64 / zoom,
        }
    }
}

/// Welcher Teil des Bildes wo im Fenster liegt. Objekte und Original liegen auf
/// demselben Raster aus Gerätepixeln, das am Bildpixel 0/0 beginnt.
#[derive(Debug, Clone)]
pub(super) struct View {
    /// Der gezeigte Ausschnitt des Originals.
    shown: PixelRect,
    /// Die Fläche im Fenster, leer bis zum ersten Zeichnen.
    bounds: Bounds<Pixels>,
    /// Gerätepixel je Fensterpunkt.
    device: f64,
    /// Gerätepixel je Bildpixel, `None` heißt eingepasst.
    zoom: Option<f64>,
    /// Der Bildpunkt in der Mitte der Fläche.
    center: edit::Point,
}

impl View {
    pub(super) fn new() -> View {
        View {
            shown: PixelRect {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
            },
            bounds: Bounds::default(),
            device: 1.,
            zoom: None,
            center: edit::Point { x: 0., y: 0. },
        }
    }

    pub(super) fn show(&mut self, shown: PixelRect) {
        self.shown = shown;
        self.settle();
    }

    /// Die Fläche im Fenster und der Retina-Faktor sind jetzt diese.
    pub(super) fn place(&mut self, bounds: Bounds<Pixels>, device: f32) {
        self.bounds = bounds;
        self.device = f64::from(device);
        self.settle();
    }

    /// Gerätepixel je Bildpixel.
    pub(super) fn zoom(&self) -> f64 {
        self.zoom.unwrap_or_else(|| {
            let (width, height) = self.surface();
            if width <= 0. || height <= 0. || self.shown.w == 0 || self.shown.h == 0 {
                return 1.;
            }
            let free = |space: f64| (space - 2. * PADDING * self.device).max(1.);
            let fitting = free(width) / f64::from(self.shown.w);
            fitting.min(free(height) / f64::from(self.shown.h)).min(1.)
        })
    }

    pub(super) fn zoom_in(&mut self) {
        let above = self.zoom() * (1. + 1e-6);
        self.set_zoom(ZOOMS.into_iter().find(|zoom| *zoom > above));
    }

    pub(super) fn zoom_out(&mut self) {
        let below = self.zoom() * (1. - 1e-6);
        self.set_zoom(ZOOMS.into_iter().rev().find(|zoom| *zoom < below));
    }

    /// Ohne weitere Stufe bleibt alles, wie es ist.
    fn set_zoom(&mut self, zoom: Option<f64>) {
        if zoom.is_some() {
            self.zoom = zoom;
            self.settle();
        }
    }

    pub(super) fn fit(&mut self) {
        self.zoom = None;
        self.settle();
    }

    pub(super) fn scroll(&mut self, delta: Point<Pixels>) {
        let per_point = self.device / self.zoom();
        self.center.x -= f64::from(delta.x) * per_point;
        self.center.y -= f64::from(delta.y) * per_point;
        self.settle();
    }

    /// Schiebt das Bild gerade so weit, dass `target` mit etwas Abstand zu sehen ist.
    /// Eingepasst bleibt es, wo es ist, denn dann lässt es sich nicht schieben.
    pub(super) fn reveal(&mut self, target: Bounds<Pixels>) {
        let shift = |start: Pixels, end: Pixels, low: Pixels, high: Pixels| {
            let margin = ((high - low - (end - start)) / 2.).clamp(px(0.), px(PADDING as f32));
            let (to_start, to_end) = (low + margin - start, high - margin - end);
            // Passt es nicht ganz hinein, zählt der Anfang.
            to_end.min(px(0.)).max(to_start)
        };
        let (t, b) = (target, self.bounds);
        self.scroll(point(
            shift(t.left(), t.right(), b.left(), b.right()),
            shift(t.top(), t.bottom(), b.top(), b.bottom()),
        ));
    }

    /// Lässt neben dem Bild nur dann mehr Platz als den Rand, wenn es ganz
    /// hineinpasst; dann liegt es in der Mitte.
    fn settle(&mut self) {
        let zoom = self.zoom();
        let (width, height) = self.surface();
        let limited = |center: f64, start: u32, length: u32, space: f64| {
            let half = f64::from(length) / 2.;
            let middle = f64::from(start) + half;
            let reach = half + (PADDING * self.device - space / 2.) / zoom;
            center.clamp(middle - reach.max(0.), middle + reach.max(0.))
        };
        let shown = self.shown;
        self.center = edit::Point {
            x: limited(self.center.x, shown.x, shown.w, width),
            y: limited(self.center.y, shown.y, shown.h, height),
        };
    }

    /// Breite und Höhe der Fläche in Gerätepixeln.
    fn surface(&self) -> (f64, f64) {
        let size = self.bounds.size;
        (
            f64::from(size.width) * self.device,
            f64::from(size.height) * self.device,
        )
    }

    /// Wo Bildpixel 0/0 liegt, in Gerätepixeln des Fensters. Ganzzahlig, damit bei
    /// 100 % jedes Bildpixel genau ein Gerätepixel trifft.
    fn origin(&self) -> (i64, i64) {
        let (middle, zoom) = (self.bounds.center(), self.zoom());
        let at = |middle: Pixels, center: f64| {
            (f64::from(middle) * self.device - center * zoom).round() as i64
        };
        (at(middle.x, self.center.x), at(middle.y, self.center.y))
    }

    pub(super) fn to_image(&self, at: Point<Pixels>) -> edit::Point {
        let ((x, y), zoom) = (self.origin(), self.zoom());
        edit::Point {
            x: (f64::from(at.x) * self.device - x as f64) / zoom,
            y: (f64::from(at.y) * self.device - y as f64) / zoom,
        }
    }

    /// So viele Bildpixel sind `points` Fensterpunkte.
    pub(super) fn image_pixels(&self, points: f64) -> f64 {
        points * self.device / self.zoom()
    }

    pub(super) fn to_window(&self, at: edit::Point) -> Point<Pixels> {
        let ((x, y), zoom) = (self.origin(), self.zoom());
        point(
            px(((x as f64 + at.x * zoom) / self.device) as f32),
            px(((y as f64 + at.y * zoom) / self.device) as f32),
        )
    }

    /// Der sichtbare Teil des gezeigten Ausschnitts, ab Bildpixel 0/0, mit `margin`
    /// Gerätepixeln rundherum.
    pub(super) fn visible(&self, margin: i64) -> Area {
        let (x, y) = self.origin();
        let edge = |at: Pixels| f64::from(at) * self.device;
        let surface = Area {
            x0: edge(self.bounds.left()).floor() as i64 - x - margin,
            y0: edge(self.bounds.top()).floor() as i64 - y - margin,
            x1: edge(self.bounds.right()).ceil() as i64 - x + margin,
            y1: edge(self.bounds.bottom()).ceil() as i64 - y + margin,
        };
        surface.intersect(&Area::rounded(self.shown, self.zoom()))
    }

    /// Die Mitte des sichtbaren Bildteils im Fenster, `None` vor dem ersten Zeichnen.
    pub(super) fn picture_center(&self) -> Option<Point<Pixels>> {
        let visible = self.visible(0);
        (!visible.is_empty()).then(|| self.area_in_window(visible).center())
    }

    /// Ob dieser Bildpunkt zum gezeigten Ausschnitt gehört.
    pub(super) fn shows(&self, at: edit::Point) -> bool {
        let within = |at: f64, start: u32, length: u32| {
            let start = f64::from(start);
            (start..start + f64::from(length)).contains(&at)
        };
        let PixelRect { x, y, w, h } = self.shown;
        within(at.x, x, w) && within(at.y, y, h)
    }

    /// Wo diese Bildpixel im Fenster liegen, auf ganzen Gerätepixeln.
    pub(super) fn pixels_in_window(&self, rect: PixelRect) -> Bounds<Pixels> {
        self.area_in_window(Area::rounded(rect, self.zoom()))
    }

    /// Der gezeigte Ausschnitt ohne `inner`, in bis zu vier Streifen.
    pub(super) fn around(&self, inner: PixelRect) -> impl Iterator<Item = Bounds<Pixels>> {
        let all = Area::rounded(self.shown, self.zoom());
        let inner = Area::rounded(inner, self.zoom());
        let beside = Area {
            y0: inner.y0,
            y1: inner.y1,
            ..all
        };
        let strips = [
            Area {
                y1: inner.y0,
                ..all
            },
            Area {
                y0: inner.y1,
                ..all
            },
            Area {
                x1: inner.x0,
                ..beside
            },
            Area {
                x0: inner.x1,
                ..beside
            },
        ];
        let strips = strips.into_iter().filter(|strip| !strip.is_empty());
        strips.map(|strip| self.area_in_window(strip))
    }

    fn area_in_window(&self, area: Area) -> Bounds<Pixels> {
        let (x, y) = self.origin();
        let points = |pixels: i64| px((pixels as f64 / self.device) as f32);
        Bounds::new(
            point(points(x + area.x0), points(y + area.y0)),
            size(points(area.x1 - area.x0), points(area.y1 - area.y0)),
        )
    }
}

/// Ein Bild und wo es ab Bildpixel 0/0 liegt.
type Sprite = (Area, Arc<RenderImage>);

/// Das Original, zerlegt, falls es für eine Textur zu groß ist.
pub(super) struct Original {
    pub width: u32,
    pub height: u32,
    pub(super) tiles: Vec<(PixelRect, Arc<RenderImage>)>,
}

impl Original {
    /// Wandelt alle Pixel um, gehört also in den Hintergrund.
    pub(super) fn new(image: RgbaImage) -> Original {
        let (width, height) = image.dimensions();
        let whole = PixelRect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        };
        let tiles = if width <= MAX_TEXTURE && height <= MAX_TEXTURE {
            vec![(whole, to_render(image))]
        } else {
            let parts = |length: u32| {
                (0..length)
                    .step_by(MAX_TEXTURE as usize)
                    .map(move |at| (at, MAX_TEXTURE.min(length - at)))
            };
            parts(height)
                .flat_map(|(y, h)| parts(width).map(move |(x, w)| PixelRect { x, y, w, h }))
                .map(|part| {
                    let PixelRect { x, y, w, h } = part;
                    (part, to_render(crop_imm(&image, x, y, w, h).to_image()))
                })
                .collect()
        };
        Original {
            width,
            height,
            tiles,
        }
    }

    fn sprites(&self, zoom: f64, visible: Area) -> impl Iterator<Item = Sprite> {
        self.tiles.iter().filter_map(move |(part, image)| {
            let area = Area::rounded(*part, zoom);
            (!area.intersect(&visible).is_empty()).then(|| (area, image.clone()))
        })
    }

    pub(super) fn images(&self) -> impl Iterator<Item = Arc<RenderImage>> {
        self.tiles.iter().map(|(_, image)| image.clone())
    }
}

/// Die gezeichneten Objekte, jedes ein eigenes Bild. So kostet eine Änderung nur
/// das eine Objekt.
#[derive(Default)]
pub(super) struct Layers(Vec<Layer>);

pub(super) struct Layer {
    /// So, wie es gezeichnet ist.
    object: Object,
    zoom: f64,
    /// Der ganze Kasten des Objekts.
    full: Area,
    /// Der gezeichnete Teil davon.
    drawn: Option<Sprite>,
    /// Um wie viele Gerätepixel das Objekt seither verschoben ist.
    offset: (i64, i64),
}

impl Layer {
    fn new(object: &Object, factor: f64, zoom: f64) -> Layer {
        Layer {
            object: object.clone(),
            zoom,
            full: Area::touched(draw::bounds(object, factor), zoom),
            drawn: None,
            offset: (0, 0),
        }
    }

    /// Um wie viele Gerätepixel dieses Bild zu verschieben ist, damit es `object`
    /// zeigt. Ohne `rough` nur, wenn das genau aufgeht.
    fn offset_to(&self, object: &Object, zoom: f64, rough: bool) -> Option<(i64, i64)> {
        if self.zoom != zoom {
            return None;
        }
        if self.object == *object {
            return Some((0, 0));
        }
        let by = edit::shift(&self.object, object)?;
        let pixels = |by: f64| {
            let (exact, whole) = (by * zoom, (by * zoom).round());
            let close = rough || (exact - whole).abs() < 1e-3;
            (close && whole.abs() < 1e9).then_some(whole as i64)
        };
        Some((pixels(by.x)?, pixels(by.y)?))
    }

    fn sprite(&self) -> Option<Sprite> {
        let (area, image) = self.drawn.as_ref()?;
        Some((area.moved(self.offset), image.clone()))
    }
}

impl Layers {
    /// Zeichnet, was sich geändert hat oder erst jetzt zu sehen ist. Verschobenes
    /// behält sein Bild. Das Objekt `moving` wird gerade gezogen und liegt dabei bis
    /// zu ein halbes Gerätepixel daneben, statt jedes Mal neu zu entstehen. Zurück
    /// kommen die abgelösten Bilder, der Aufrufer gibt sie frei.
    pub(super) fn update(
        &mut self,
        objects: &[Object],
        factor: f64,
        view: &View,
        moving: Option<usize>,
    ) -> Vec<Arc<RenderImage>> {
        let (zoom, visible) = (view.zoom(), view.visible(0));
        let mut old: Vec<_> = std::mem::take(&mut self.0).into_iter().map(Some).collect();
        let mut replaced = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            let rough = moving == Some(index);
            // Ist ein Objekt davor weggefallen, liegt das eigene Bild woanders.
            let same = old
                .iter()
                .position(|layer| layer.as_ref().is_some_and(|l| l.object == *object));
            let known = [Some(index), same]
                .into_iter()
                .flatten()
                .chain(0..old.len())
                .find_map(|at| {
                    let layer = old.get(at)?.as_ref()?;
                    Some((at, layer.offset_to(object, zoom, rough)?))
                })
                .and_then(|(at, offset)| {
                    let layer = old[at].take()?;
                    Some(Layer { offset, ..layer })
                });
            let mut layer = known.unwrap_or_else(|| Layer::new(object, factor, zoom));
            let needed = layer.full.moved(layer.offset).intersect(&visible);
            let covered = needed.is_empty()
                || layer
                    .sprite()
                    .is_some_and(|(area, _)| area.contains(&needed));
            if !covered {
                replaced.extend(layer.drawn.take().map(|(_, image)| image));
                layer = Layer::new(object, factor, zoom);
                let area = layer.full.intersect(&view.visible(MARGIN));
                layer.drawn = draw_layer(object, factor, area, zoom);
            }
            self.0.push(layer);
        }
        let left = old.into_iter().flatten();
        replaced.extend(left.filter_map(|layer| Some(layer.drawn?.1)));
        replaced
    }

    /// Von unten nach oben.
    pub(super) fn sprites(&self) -> impl Iterator<Item = Sprite> {
        self.0.iter().filter_map(Layer::sprite)
    }
}

fn draw_layer(object: &Object, factor: f64, area: Area, zoom: f64) -> Option<Sprite> {
    let image = draw::layer(slice::from_ref(object), factor, area.to_image(zoom), zoom);
    let Some(image) = image else {
        // Nur bei einer Fläche von über 15.000 Gerätepixeln möglich.
        eprintln!("Objekt nicht gezeichnet, {area:?} ist zu groß");
        return None;
    };
    // `layer` rundet auf ganze Pixel, es zählt die Größe des Bildes.
    let area = Area {
        x1: area.x0 + i64::from(image.width()),
        y1: area.y0 + i64::from(image.height()),
        ..area
    };
    Some((area, Arc::new(RenderImage::new(vec![Frame::new(image)]))))
}

/// Alles, was ein Durchgang malt.
struct Scene {
    /// Darüber hinaus bleibt Weggeschnittenes verborgen.
    mask: Bounds<Pixels>,
    sprites: Vec<(Bounds<Pixels>, Arc<RenderImage>)>,
    /// Die Fläche selbst, so weit dürfen Griffe über das Bild hinausragen.
    surface: Bounds<Pixels>,
    marks: Vec<PaintQuad>,
}

impl EditorWindow {
    fn scene(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Scene> {
        self.view.place(bounds, window.scale_factor());
        self.follow_caret(window);
        let original = self.original()?;
        let visible = self.view.visible(0);
        let mut sprites: Vec<Sprite> = original.sprites(self.view.zoom(), visible).collect();
        let (objects, moving) = (self.shown_objects(), self.moving());
        let replaced = self
            .layers
            .update(&objects, self.factor, &self.view, moving);
        for image in replaced {
            cx.drop_image(image, Some(window));
        }
        sprites.extend(self.layers.sprites());
        Some(Scene {
            mask: self.view.area_in_window(visible),
            sprites: sprites
                .into_iter()
                .map(|(area, image)| (self.view.area_in_window(area), image))
                .collect(),
            surface: bounds,
            marks: self.marks(cx),
        })
    }

    /// Rahmen und Griffe des markierten Objekts, Einfügemarke und Auswahl beim Tippen
    /// oder der Zuschnittrahmen. Sie gibt es nur im Fenster, nie in einer Datei.
    pub(super) fn marks(&self, cx: &App) -> Vec<PaintQuad> {
        if let Some(typing) = &self.typing {
            return typing.marks(&self.view, cx);
        }
        if let Some(frame) = self.shown_frame() {
            return cropping::marks(frame, &self.view, cx);
        }
        let Some(Object { shape, .. }) = self.marked_object() else {
            return Vec::new();
        };
        let accent = cx.theme().blue;
        let corners = |x: f64, y: f64, (w, h): (f64, f64)| {
            let corner = |x, y| self.view.to_window(edit::Point { x, y });
            Bounds::from_corners(corner(x, y), corner(x + w, y + h))
        };
        let frame = match &shape {
            Shape::Rect { rect, .. } => Some(corners(rect.x, rect.y, (rect.w, rect.h))),
            Shape::Arrow { .. } => None,
            Shape::Text { at, text, size } => {
                let size = draw::text_size(text, *size, self.factor);
                Some(corners(at.x, at.y, size))
            }
        };
        let frame = frame.map(|frame| outline(frame, accent, BorderStyle::Solid));
        let grips = grips(&shape, self.factor, &self.view);
        let handles = grips
            .into_iter()
            .map(|grip| handle_mark(grip.shown, accent));
        frame.into_iter().chain(handles).collect()
    }
}

pub(super) fn handle_mark(at: Point<Pixels>, border: Hsla) -> PaintQuad {
    let bounds = Bounds::centered_at(at, size(HANDLE, HANDLE));
    quad(bounds, px(1.), white(), px(1.), border, BorderStyle::Solid)
}

pub(super) fn surface(editor: Entity<EditorWindow>) -> impl IntoElement {
    let dragged = editor.downgrade();
    let typed = editor.clone();
    canvas(
        move |bounds, window, cx| editor.update(cx, |editor, cx| editor.scene(bounds, window, cx)),
        move |bounds, scene, window, cx| {
            let Some(scene) = scene else {
                return;
            };
            let Scene {
                mask,
                sprites,
                surface,
                marks,
            } = scene;
            window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                for (bounds, image) in sprites {
                    let painted =
                        window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
                    if let Err(err) = painted {
                        eprintln!("Bild im Editor nicht gezeichnet: {err:#}");
                    }
                }
            });
            window.with_content_mask(Some(ContentMask { bounds: surface }), |window| {
                marks.into_iter().for_each(|mark| window.paint_quad(mark));
            });
            follow_drag(dragged, window);
            let input = typed.read(cx);
            if input.typing.is_some() {
                let focus = input.focus.clone();
                window.handle_input(&focus, ElementInputHandler::new(bounds, typed), cx);
            }
        },
    )
    .size_full()
}

/// Meldet Bewegen und Loslassen aus dem ganzen Fenster und darüber hinaus, denn ein
/// Ziehen endet nicht am Rand der Bildfläche. Zuerst hier, damit es kein Knopf
/// abfangen kann.
fn follow_drag(editor: WeakEntity<EditorWindow>, window: &mut Window) {
    let moved = editor.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            // Scheitert nur, wenn die Ansicht schon weg ist.
            moved
                .update(cx, |editor, cx| editor.mouse_moved(event, cx))
                .ok();
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            editor
                .update(cx, |editor, cx| editor.mouse_up(event, cx))
                .ok();
        }
    });
}
