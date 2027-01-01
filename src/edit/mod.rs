//! Dokument des Bildeditors, frei von GPUI und macOS. Koordinaten sind Pixel
//! des Originals, y zeigt nach unten.

pub mod geometry;
pub mod history;
pub mod text;

pub use geometry::*;
pub use history::History;
pub use text::{Measure, Target, TextEdit};

use serde::{Deserialize, Serialize};

/// Linienstärken in Punkten, Start ist 3.
pub const LINES: [f64; 6] = [1., 2., 3., 5., 8., 12.];
/// Schriftgrößen in Punkten, Start ist 20.
pub const TEXT_SIZES: [f64; 6] = [12., 16., 20., 28., 40., 64.];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Rechteck mit `w`, `h` >= 0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl From<PixelRect> for Rect {
    fn from(rect: PixelRect) -> Rect {
        Rect {
            x: rect.x.into(),
            y: rect.y.into(),
            w: rect.w.into(),
            h: rect.h.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    #[default]
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
    Black,
    White,
}

impl Color {
    pub const ALL: [Color; 8] = [
        Color::Red,
        Color::Orange,
        Color::Yellow,
        Color::Green,
        Color::Blue,
        Color::Violet,
        Color::Black,
        Color::White,
    ];
}

/// `line` und `size` sind Punkte, im Bild zählen sie mal dem Retina-Faktor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Shape {
    Rect {
        rect: Rect,
        line: f64,
    },
    Arrow {
        from: Point,
        to: Point,
        line: f64,
    },
    /// `at` ist die linke obere Ecke, mehrzeilig mit `\n`.
    Text {
        at: Point,
        text: String,
        size: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub shape: Shape,
    pub color: Color,
}

/// Alle Änderungen am Original. Das letzte Objekt liegt oben.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Edits {
    pub crop: Option<PixelRect>,
    pub objects: Vec<Object>,
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.crop.is_none() && self.objects.is_empty()
    }

    /// Begrenzt den Zuschnitt auf das Bild. `false`, wenn er dabei ganz
    /// entfiel; ohne Zuschnitt `true`.
    pub fn clamp_crop(&mut self, width: u32, height: u32) -> bool {
        let Some(c) = self.crop else {
            return true;
        };
        // u64, damit x + w bei extremen Werten nicht überläuft.
        let x1 = (c.x as u64 + c.w as u64).min(width as u64);
        let y1 = (c.y as u64 + c.h as u64).min(height as u64);
        if (c.x as u64) >= x1 || (c.y as u64) >= y1 {
            self.crop = None;
            return false;
        }
        self.crop = Some(PixelRect {
            x: c.x,
            y: c.y,
            w: (x1 - c.x as u64) as u32,
            h: (y1 - c.y as u64) as u32,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crop(x: u32, y: u32, w: u32, h: u32) -> PixelRect {
        PixelRect { x, y, w, h }
    }

    fn with_crop(c: Option<PixelRect>) -> Edits {
        Edits {
            crop: c,
            objects: vec![],
        }
    }

    #[test]
    fn empty_means_no_crop_and_no_objects() {
        assert!(Edits::default().is_empty());
        assert!(!with_crop(Some(crop(0, 0, 5, 5))).is_empty());
        let mut e = Edits::default();
        e.objects.push(Object {
            shape: Shape::Text {
                at: Point { x: 0., y: 0. },
                text: "a".into(),
                size: 20.,
            },
            color: Color::Red,
        });
        assert!(!e.is_empty());
    }

    #[test]
    fn clamp_without_crop_is_true() {
        let mut e = Edits::default();
        assert!(e.clamp_crop(100, 100));
        assert_eq!(e.crop, None);
    }

    #[test]
    fn clamp_keeps_crop_inside() {
        let mut e = with_crop(Some(crop(10, 10, 20, 20)));
        assert!(e.clamp_crop(100, 100));
        assert_eq!(e.crop, Some(crop(10, 10, 20, 20)));
    }

    #[test]
    fn clamp_cuts_half_outside() {
        let mut e = with_crop(Some(crop(90, 80, 50, 50)));
        assert!(e.clamp_crop(100, 100));
        assert_eq!(e.crop, Some(crop(90, 80, 10, 20)));
    }

    #[test]
    fn clamp_drops_fully_outside() {
        for c in [crop(100, 0, 10, 10), crop(0, 200, 10, 10), crop(5, 5, 0, 5)] {
            let mut e = with_crop(Some(c));
            assert!(!e.clamp_crop(100, 100), "{c:?}");
            assert_eq!(e.crop, None);
        }
        let mut e = with_crop(Some(crop(0, 0, 5, 5)));
        assert!(!e.clamp_crop(0, 0));
    }

    #[test]
    fn clamp_does_not_overflow() {
        let mut e = with_crop(Some(crop(u32::MAX, u32::MAX, u32::MAX, u32::MAX)));
        assert!(!e.clamp_crop(100, 100));
        let mut e = with_crop(Some(crop(1, 1, u32::MAX, u32::MAX)));
        assert!(e.clamp_crop(100, 100));
        assert_eq!(e.crop, Some(crop(1, 1, 99, 99)));
    }

    #[test]
    fn json_round_trip() {
        let e = Edits {
            crop: Some(crop(1, 2, 30, 40)),
            objects: vec![
                Object {
                    shape: Shape::Rect {
                        rect: Rect {
                            x: 1.5,
                            y: 2.,
                            w: 3.,
                            h: 4.,
                        },
                        line: 3.,
                    },
                    color: Color::Violet,
                },
                Object {
                    shape: Shape::Arrow {
                        from: Point { x: 0., y: 1. },
                        to: Point { x: 5., y: 6. },
                        line: 8.,
                    },
                    color: Color::default(),
                },
                Object {
                    shape: Shape::Text {
                        at: Point { x: 9., y: 9. },
                        text: "Hä\n😀".into(),
                        size: 20.,
                    },
                    color: Color::White,
                },
            ],
        };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<Edits>(&json).unwrap(), e);
    }

    /// Der Editor erkennt ein Objekt daran wieder, dass es genau gleich ist.
    #[test]
    fn coordinates_survive_json_exactly() {
        let lost: Vec<f64> = (0..10_000)
            .map(|i| f64::from(i) / 7.)
            .filter(|x| {
                let at = Point { x: *x, y: 0. };
                let json = serde_json::to_string(&at).unwrap();
                serde_json::from_str::<Point>(&json).unwrap() != at
            })
            .collect();
        assert_eq!(lost, [0.; 0]);
    }

    #[test]
    fn json_uses_lowercase_names_and_type_field() {
        let o = Object {
            shape: Shape::Arrow {
                from: Point { x: 0., y: 0. },
                to: Point { x: 1., y: 1. },
                line: 3.,
            },
            color: Color::Red,
        };
        let v = serde_json::to_value(&o).unwrap();
        assert_eq!(v["shape"]["type"], "arrow");
        assert_eq!(v["color"], "red");
        assert_eq!(Color::default(), Color::Red);
    }
}
