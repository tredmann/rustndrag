/// Kleinste erlaubte Kantenlänge einer Auswahl in Punkten.
pub const MIN_SELECTION: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointF {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl RectF {
    /// Rechteck aus zwei gegenüberliegenden Ecken, in beliebiger Richtung.
    pub fn from_corners(a: PointF, b: PointF) -> RectF {
        RectF {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: (a.x - b.x).abs(),
            h: (a.y - b.y).abs(),
        }
    }

    pub fn contains(&self, p: PointF) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    pub fn intersect(&self, other: &RectF) -> Option<RectF> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        (x1 > x0 && y1 > y0).then(|| RectF {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    }
}

/// Rechnet eine Auswahl (Punkte, relativ zur linken oberen Ecke des Monitors)
/// in Bildpixel um. Die Auswahl wird auf den Monitor begrenzt. Gerundet werden
/// die Kanten, nicht Breite und Höhe, damit benachbarte Auswahlen lückenlos
/// aneinander anschließen. `None`, wenn eine Kante nach dem Begrenzen kürzer
/// als `MIN_SELECTION` Punkte ist.
pub fn selection_to_pixels(
    sel: RectF,
    display_size: (f64, f64),
    image_size: (u32, u32),
) -> Option<PixelRect> {
    let display = RectF {
        x: 0.,
        y: 0.,
        w: display_size.0,
        h: display_size.1,
    };
    let clamped = sel.intersect(&display)?;
    if clamped.w < MIN_SELECTION || clamped.h < MIN_SELECTION {
        return None;
    }
    let sx = f64::from(image_size.0) / display_size.0;
    let sy = f64::from(image_size.1) / display_size.1;
    let edge = |v: f64, max: u32| (v.round().max(0.) as u32).min(max);
    let x0 = edge(clamped.x * sx, image_size.0);
    let y0 = edge(clamped.y * sy, image_size.1);
    let x1 = edge((clamped.x + clamped.w) * sx, image_size.0);
    let y1 = edge((clamped.y + clamped.h) * sy, image_size.1);
    Some(PixelRect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// Globale Bildschirmkoordinate in Koordinaten relativ zur Ecke eines Monitors.
pub fn global_to_display(p: PointF, display_frame: RectF) -> PointF {
    PointF {
        x: p.x - display_frame.x,
        y: p.y - display_frame.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners_normalize_in_any_direction() {
        let r = RectF::from_corners(PointF { x: 50., y: 40. }, PointF { x: 10., y: 20. });
        assert_eq!(
            r,
            RectF {
                x: 10.,
                y: 20.,
                w: 40.,
                h: 20.
            }
        );
    }
    #[test]
    fn retina_selection_doubles() {
        let sel = RectF {
            x: 10.,
            y: 20.,
            w: 100.,
            h: 50.,
        };
        assert_eq!(
            selection_to_pixels(sel, (1512., 982.), (3024, 1964)),
            Some(PixelRect {
                x: 20,
                y: 40,
                w: 200,
                h: 100
            })
        );
    }
    #[test]
    fn selection_is_clamped_to_display() {
        let sel = RectF {
            x: -20.,
            y: 900.,
            w: 120.,
            h: 500.,
        };
        assert_eq!(
            selection_to_pixels(sel, (1000., 1000.), (1000, 1000)),
            Some(PixelRect {
                x: 0,
                y: 900,
                w: 100,
                h: 100
            })
        );
    }
    #[test]
    fn tiny_selection_is_rejected() {
        let sel = RectF {
            x: 5.,
            y: 5.,
            w: 2.,
            h: 80.,
        };
        assert_eq!(selection_to_pixels(sel, (1000., 1000.), (1000, 1000)), None);
    }
    #[test]
    fn negative_display_origin_maps_to_local() {
        let frame = RectF {
            x: -1920.,
            y: -200.,
            w: 1920.,
            h: 1080.,
        };
        assert_eq!(
            global_to_display(
                PointF {
                    x: -1900.,
                    y: -150.
                },
                frame
            ),
            PointF { x: 20., y: 50. }
        );
    }

    #[test]
    fn second_display_at_negative_origin_maps_to_pixels() {
        let frame = RectF {
            x: -1920.,
            y: -200.,
            w: 1920.,
            h: 1080.,
        };
        let a = global_to_display(
            PointF {
                x: -1900.,
                y: -150.,
            },
            frame,
        );
        let b = global_to_display(
            PointF {
                x: -1800.,
                y: -100.,
            },
            frame,
        );
        let sel = RectF::from_corners(a, b);
        assert_eq!(
            selection_to_pixels(sel, (1920., 1080.), (1920, 1080)),
            Some(PixelRect {
                x: 20,
                y: 50,
                w: 100,
                h: 50
            })
        );
    }

    #[test]
    fn adjacent_selections_share_pixel_edge_at_fractional_scale() {
        // Skalierung 1.5: Die gemeinsame Kante bei 20.6 Punkten liegt bei 30.9 Pixel (-> 31).
        // Kantenrundung ergibt 15..31, Rundung der Breite ergäbe 15..30.
        let size = (100., 100.);
        let img = (150, 150);
        let left = RectF {
            x: 10.3,
            y: 0.,
            w: 10.3,
            h: 50.,
        };
        let right = RectF {
            x: 20.6,
            y: 0.,
            w: 40.,
            h: 50.,
        };
        let l = selection_to_pixels(left, size, img).unwrap();
        let r = selection_to_pixels(right, size, img).unwrap();
        assert_eq!(l.x + l.w, r.x);
    }

    #[test]
    fn side_of_exactly_min_selection_is_accepted() {
        let sel = RectF {
            x: 10.,
            y: 10.,
            w: 3.0,
            h: 3.0,
        };
        assert_eq!(
            selection_to_pixels(sel, (100., 100.), (100, 100)),
            Some(PixelRect {
                x: 10,
                y: 10,
                w: 3,
                h: 3
            })
        );
    }

    #[test]
    fn selection_outside_display_is_rejected() {
        let sel = RectF {
            x: 200.,
            y: 200.,
            w: 50.,
            h: 50.,
        };
        assert_eq!(selection_to_pixels(sel, (100., 100.), (100, 100)), None);
    }
}
