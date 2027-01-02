use std::sync::Weak;
use std::time::Duration;

use gpui::{Entity, TestAppContext, VisualTestContext, point, px, size};
use image::RgbaImage;

use super::*;
use crate::ui::theme;
use crate::ui::thumb_cache::to_render;

fn picture() -> Arc<RenderImage> {
    to_render(RgbaImage::new(8, 6))
}

fn remains(image: Arc<RenderImage>) -> Remains {
    let place = |x, y, w, h| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    Remains {
        tile: place(20., 20., 180., 172.),
        name: "a".into(),
        size: "1 KB".into(),
        look: TileLook::Selected,
        picture: Some((image, place(26., 26., 152., 114.))),
    }
}

fn debris(cx: &mut TestAppContext) -> (Entity<Debris>, &mut VisualTestContext) {
    cx.update(theme::init);
    cx.add_window_view(|_, cx| Debris::new(cx))
}

fn add(debris: &Entity<Debris>, cx: &mut VisualTestContext) -> Weak<RenderImage> {
    let image = picture();
    let weak = Arc::downgrade(&image);
    debris.update(cx, |debris, cx| debris.add(vec![remains(image)], cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("shard-0-0").is_some());
    weak
}

#[gpui::test]
fn images_are_released_at_the_end(cx: &mut TestAppContext) {
    let (debris, cx) = debris(cx);
    let image = add(&debris, cx);
    cx.executor().advance_clock(Duration::from_millis(450));
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
    assert!(image.upgrade().is_none());
    assert!(debris.read_with(cx, |debris, _| debris.batches.is_empty()));
}

#[gpui::test]
fn images_are_released_with_the_window(cx: &mut TestAppContext) {
    let (debris, cx) = debris(cx);
    let image = add(&debris, cx);
    drop(debris);
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(image.upgrade().is_none());
}
