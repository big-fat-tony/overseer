//! The pointer over the ground, if the pack has the game's: for the dodge trainer and the replay alike.
use crate::{dom::*, load};
use ovr_league::cursor::{side, Picture};
use ovr_league::{listed, CURSOR, ENEMY, LIST};
use wasm_bindgen::{prelude::*, Clamped, JsCast};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, HtmlElement, ImageData, Url};

/// One picture. Its address can only be made by this page, and nobody else can use it.
pub struct Drawn {
    pub url: String,
    /// How wide it is, and where in it the tip is, in its own pixels.
    pub wide: f64,
    pub tip: [f64; 2],
}
impl Drawn {
    pub async fn new(p: &Picture) -> Result<Drawn, JsValue> {
        let c: web_sys::HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
        c.set_width(p.wide as u32);
        c.set_height(p.high as u32);
        let ink: web_sys::CanvasRenderingContext2d = c.get_context("2d")?.ok_or("no canvas")?.unchecked_into();
        ink.put_image_data(&ImageData::new_with_u8_clamped_array(Clamped(&p.rgba), p.wide as u32)?, 0., 0.)?;
        let made = js_sys::Promise::new(&mut |done, failed| {
            if let Err(e) = c.to_blob(&done) {
                let _ = failed.call1(&JsValue::NULL, &e);
            }
        });
        let url = Url::create_object_url_with_blob(&JsFuture::from(made).await?.dyn_into::<Blob>()?)?;
        Ok(Drawn { url, wide: p.wide as f64, tip: p.tip().map(|v| v as f64) })
    }
    /// As the pointer of the page, as large on the screen as in the game: its pixels are the screen's, whatever the page is scaled by.
    fn words(&self, otherwise: &str) -> String {
        let k = window().device_pixel_ratio();
        let [x, y] = self.tip.map(|v| (v / k).round());
        format!("image-set(url({}) {k}x) {x} {y}, {otherwise}", self.url)
    }
}
impl Drop for Drawn {
    fn drop(&mut self) {
        let _ = Url::revoke_object_url(&self.url);
    }
}
/// `scale`: `CursorScale` of the game's settings. None: usual.
fn wide(scale: Option<f64>) -> usize {
    side(scale.unwrap_or(0.5))
}
async fn file(assets: &str, name: &str) -> Option<Picture> {
    Picture::unpack(&load::fetch(&format!("{assets}/{name}")).await.ok()?)
}
/// The pointer over the ground of the trainer looks as in the game. It does as long as what this gives is kept.
pub async fn over_ground(stage: &HtmlElement, assets: &str, scale: Option<f64>) -> Option<Drawn> {
    let d = Drawn::new(&file(assets, CURSOR).await?.sized(wide(scale))).await.map_err(|e| crate::log(&e)).ok()?;
    stage.style().set_property("--ovr-cursor", &d.words("crosshair")).ok()?;
    Some(d)
}

/// One look of it, for the page's own pointer and to be drawn into the picture, where it can have any size.
struct Look {
    pointer: Drawn,
    drawn: Drawn,
}
impl Look {
    async fn get(assets: &str, name: &str, wide: usize) -> Option<Look> {
        let p = file(assets, name).await?;
        let made = async { Ok::<_, JsValue>(Look { pointer: Drawn::new(&p.sized(wide)).await?, drawn: Drawn::new(&p).await? }) };
        made.await.map_err(|e| crate::log(&e)).ok()
    }
}
/// The game's cursor over the replay.
pub struct Cursor {
    usual: Look,
    /// Over an enemy; None: the pack does not have it.
    enemy: Option<Look>,
    /// So wide it is in the game, in pixels of the screen.
    pub wide: f64,
}
impl Cursor {
    /// None: the pack has none, or not yet.
    pub async fn get(assets: &str, scale: Option<f64>) -> Option<Cursor> {
        let has = listed(&load::fetch(&format!("{assets}/{LIST}")).await.ok()?);
        let has = |name: &str| has.iter().any(|n| n == name);
        if !has(CURSOR) {
            return None;
        }
        let wide = wide(scale);
        let usual = Look::get(assets, CURSOR, wide).await?;
        let enemy = if has(ENEMY) { Look::get(assets, ENEMY, wide).await } else { None };
        Some(Cursor { usual, enemy, wide: wide as f64 })
    }
    fn look(&self, enemy: bool) -> &Look {
        self.enemy.as_ref().filter(|_| enemy).unwrap_or(&self.usual)
    }
    /// For the page's own pointer.
    pub fn words(&self, enemy: bool) -> String {
        self.look(enemy).pointer.words("default")
    }
    pub fn drawn(&self, enemy: bool) -> &Drawn {
        &self.look(enemy).drawn
    }
}
