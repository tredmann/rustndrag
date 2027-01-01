//! Die Bildfläche: Umrechnung zwischen Fenster und Bild, das Original und die
//! Objekte darüber.

use std::slice;
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Corners, Entity, IntoElement, Pixels, Point, RenderImage,
    Styled as _, Window, canvas, point, px, size,
};
use image::imageops::crop_imm;
use image::{Frame, RgbaImage};

use super::EditorWindow;
use crate::edit::{self, Object, PixelRect, Rect};
use crate::platform::draw::{self, MAX_TEXTURE};
use crate::ui::thumb_cache::to_render;

/// Stufen für ⌘+ und ⌘−, 1 ist ein Bildpixel je Gerätepixel.
const ZOOMS: [f64; 9] = [0.1, 0.25, 0.5, 0.75, 1., 1.5, 2., 4., 8.];
/// So viele Gerätepixel reicht das Bild eines Objekts über den sichtbaren Bereich
/// hinaus. Erst danach zeichnet Scrollen es neu.
const MARGIN: i64 = 512;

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
            let fitting = width / f64::from(self.shown.w);
            fitting.min(height / f64::from(self.shown.h)).min(1.)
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

    /// Lässt neben dem Bild nur Platz, wenn es ganz hineinpasst; dann liegt es in
    /// der Mitte.
    fn settle(&mut self) {
        let zoom = self.zoom();
        let (width, height) = self.surface();
        let limited = |center: f64, start: u32, length: u32, space: f64| {
            let (start, length) = (f64::from(start), f64::from(length));
            let half = (space / zoom / 2.).min(length / 2.);
            center.clamp(start + half, start + length - half)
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

    // Die Werkzeuge brauchen beides.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(super) fn to_image(&self, at: Point<Pixels>) -> edit::Point {
        let ((x, y), zoom) = (self.origin(), self.zoom());
        edit::Point {
            x: (f64::from(at.x) * self.device - x as f64) / zoom,
            y: (f64::from(at.y) * self.device - y as f64) / zoom,
        }
    }

    #[cfg_attr(not(test), expect(dead_code))]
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
    object: Object,
    zoom: f64,
    /// Der ganze Kasten des Objekts.
    full: Area,
    /// Der gezeichnete Teil davon.
    drawn: Option<Sprite>,
}

impl Layers {
    /// Zeichnet, was sich geändert hat oder erst jetzt zu sehen ist. Zurück kommen
    /// die abgelösten Bilder, der Aufrufer gibt sie frei.
    pub(super) fn update(
        &mut self,
        objects: &[Object],
        factor: f64,
        view: &View,
    ) -> Vec<Arc<RenderImage>> {
        let (zoom, visible) = (view.zoom(), view.visible(0));
        let mut old = std::mem::take(&mut self.0);
        let mut replaced = Vec::new();
        for object in objects {
            let known = old
                .iter()
                .position(|layer| layer.zoom == zoom && layer.object == *object);
            let mut layer = match known {
                Some(index) => old.swap_remove(index),
                None => Layer {
                    object: object.clone(),
                    zoom,
                    full: Area::touched(draw::bounds(object, factor), zoom),
                    drawn: None,
                },
            };
            let needed = layer.full.intersect(&visible);
            let covered = match &layer.drawn {
                _ if needed.is_empty() => true,
                Some((area, _)) => area.contains(&needed),
                None => false,
            };
            if !covered {
                let area = layer.full.intersect(&view.visible(MARGIN));
                let drawn = draw_layer(object, factor, area, zoom);
                let previous = std::mem::replace(&mut layer.drawn, drawn);
                replaced.extend(previous.map(|(_, image)| image));
            }
            self.0.push(layer);
        }
        replaced.extend(old.into_iter().filter_map(|layer| Some(layer.drawn?.1)));
        replaced
    }

    /// Von unten nach oben.
    pub(super) fn sprites(&self) -> impl Iterator<Item = Sprite> {
        self.0.iter().filter_map(|layer| layer.drawn.clone())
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
}

impl EditorWindow {
    fn scene(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Scene> {
        self.view.place(bounds, window.scale_factor());
        let original = self.original()?;
        let visible = self.view.visible(0);
        let mut sprites: Vec<Sprite> = original.sprites(self.view.zoom(), visible).collect();
        let replaced = self
            .layers
            .update(&self.edits.objects, self.factor, &self.view);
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
        })
    }
}

pub(super) fn surface(editor: Entity<EditorWindow>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| editor.update(cx, |editor, cx| editor.scene(bounds, window, cx)),
        |_, scene, window, _| {
            let Some(Scene { mask, sprites }) = scene else {
                return;
            };
            window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                for (bounds, image) in sprites {
                    let painted =
                        window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
                    if let Err(err) = painted {
                        eprintln!("Bild im Editor nicht gezeichnet: {err:#}");
                    }
                }
            });
        },
    )
    .size_full()
}
