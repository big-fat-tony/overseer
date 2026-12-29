//! The pointer over the ground, if the pack has the game's.
use crate::dom::*;
use ovr_league::cursor::Picture;
use wasm_bindgen::{prelude::*, Clamped, JsCast};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, HtmlElement, ImageData, Url};

/// The pointer over the ground looks as in the game, and is as large on the screen. Gives the address of its picture.
pub async fn put_cursor(stage: &HtmlElement, p: &Picture) -> Result<String, JsValue> {
    let c: web_sys::HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    c.set_width(p.wide as u32);
    c.set_height(p.high as u32);
    let ink: web_sys::CanvasRenderingContext2d = c.get_context("2d")?.ok_or("no canvas")?.unchecked_into();
    ink.put_image_data(&ImageData::new_with_u8_clamped_array(Clamped(&p.rgba), p.wide as u32)?, 0., 0.)?;
    // (its pixels are the screen's, whatever the page is scaled by)
    let k = window().device_pixel_ratio();
    let [x, y] = p.tip().map(|v| (v as f64 / k).round());
    // (an address that only this page can make, and nobody else can use)
    let made = js_sys::Promise::new(&mut |done, failed| {
        if let Err(e) = c.to_blob(&done) {
            let _ = failed.call1(&JsValue::NULL, &e);
        }
    });
    let url = Url::create_object_url_with_blob(&JsFuture::from(made).await?.dyn_into::<Blob>()?)?;
    stage.style().set_property("--ovr-cursor", &format!("image-set(url({url}) {k}x) {x} {y}, crosshair"))?;
    Ok(url)
}
