//! Text on a small rounded card with a soft shadow: action names, notices,
//! and what the on-screen text command shows.
//!
//! GDI draws the text, twice as large and white on black, into a bitmap;
//! what comes out is how much of each pixel the letters cover. Card and
//! shadow are computed from the distance to the card's edge.

use mouseflick_core::command::{HAlign, Osd, Rgb, VAlign};
use mouseflick_core::geometry::Rect;
use windows::Win32::Foundation::{COLORREF, ERROR_INVALID_DATA, SIZE};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DeleteObject,
    FF_DONTCARE, FW_SEMIBOLD, GdiFlush, GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, HGDIOBJ,
    OUT_TT_PRECIS, SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT, TextOutW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{Error, HSTRING, Result};

use super::surface::{Bitmap, Layer, pixel};
use crate::desktop::{self, Monitor};

/// Text is drawn this much larger, then averaged down.
const OVERSAMPLE: i32 = 2;
/// The largest font in points, and the largest card in pixels.
const MAX_POINTS: u32 = 200;
const MAX_PIXELS: i64 = 8 << 20;
/// Distance from the edges of the screen, in percent of its size.
const EDGE_PERCENT: i32 = 8;

/// Where a card goes.
#[derive(Debug, Clone, Copy)]
pub enum Place {
    /// By the text's own alignment, on the screen with the pointer.
    Screen,
    /// Beside a point.
    Near(i32, i32),
}

/// Draw `osd` and show it on `layer`.
pub fn show(layer: &mut Layer, osd: &Osd, place: Place) -> Result<()> {
    let (x, y) = match place {
        Place::Near(x, y) => (x, y),
        Place::Screen => desktop::pointer().unwrap_or_default(),
    };
    let monitor = desktop::monitor_at(x, y);
    let px = font_px(osd.size, monitor.dpi, text_size_percent());
    let text = Text::draw(osd, px)?;
    let shape = Shape::around(&text, px);
    let mut bitmap = Bitmap::new(shape.width, shape.height)?;
    shape.paint(&mut bitmap, &text, osd.color);

    let card = (shape.width - 2 * shape.shadow, shape.height - 2 * shape.shadow);
    let (left, top) = match place {
        Place::Screen => align(monitor.work, card, osd.h_align, osd.v_align),
        Place::Near(x, y) => beside(monitor, card, x, y),
    };
    layer.show(bitmap, left - shape.shadow, top - shape.shadow);
    Ok(())
}

/// The "text size" in Windows' accessibility settings, 100 to 225.
pub fn text_size_percent() -> u32 {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let (mut value, mut len) = (100u32, size_of::<u32>() as u32);
    // SAFETY: writes one u32, whose size `len` gives.
    let got = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Accessibility"),
            w!("TextScaleFactor"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut len),
        )
    };
    if got == ERROR_SUCCESS { value.clamp(100, 225) } else { 100 }
}

/// Call `changed` with the new "Text size" each time it is changed in
/// Windows' settings, on a thread of its own, for as long as the process
/// lives.
pub fn watch_text_size(changed: impl Fn(u32) + Send + 'static) {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegNotifyChangeKeyValue,
        RegOpenKeyExW,
    };
    use windows::core::w;
    let _ = std::thread::Builder::new().name("text size".into()).spawn(move || {
        let mut key = HKEY::default();
        // SAFETY: `key` receives the opened key, which stays open for the
        // life of the thread, that is of the process.
        let opened = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Accessibility"),
                None,
                KEY_NOTIFY,
                &raw mut key,
            )
        };
        if opened != ERROR_SUCCESS {
            return;
        }
        let mut last = text_size_percent();
        // SAFETY: `key` is open; the call waits until a value in it changes.
        while unsafe { RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false) }
            == ERROR_SUCCESS
        {
            let now = text_size_percent();
            if now != last {
                last = now;
                changed(now);
            }
        }
    });
}

/// The pixel height of a font of so many points.
fn font_px(points: u32, dpi: u32, text_size: u32) -> i32 {
    let size = u64::from(points.clamp(1, MAX_POINTS)) * u64::from(dpi) * u64::from(text_size);
    ((size + 3600) / 7200).max(1) as i32
}

/// The place of a card on a screen, by alignment.
fn align(work: Rect, (width, height): (i32, i32), h: HAlign, v: VAlign) -> (i32, i32) {
    let (edge_x, edge_y) = (work.width() * EDGE_PERCENT / 100, work.height() * EDGE_PERCENT / 100);
    let x = match h {
        HAlign::Left => work.left + edge_x,
        HAlign::Center => work.left + (work.width() - width) / 2,
        HAlign::Right => work.right - edge_x - width,
    };
    let y = match v {
        VAlign::Top => work.top + edge_y,
        VAlign::Center => work.top + (work.height() - height) / 2,
        VAlign::Bottom => work.bottom - edge_y - height,
    };
    keep_on(work, (width, height), x, y)
}

/// Below and to the right of a point, clear of the pointer; on the other
/// side where there is no room.
fn beside(monitor: Monitor, (width, height): (i32, i32), x: i32, y: i32) -> (i32, i32) {
    let gap = (20 * monitor.dpi / 96) as i32;
    let work = monitor.work;
    let left = if x + gap + width <= work.right { x + gap } else { x - gap - width };
    let top = if y + gap + height <= work.bottom { y + gap } else { y - gap - height };
    keep_on(work, (width, height), left, top)
}

/// Moved onto the screen; a card too big for it starts at its corner.
fn keep_on(work: Rect, (width, height): (i32, i32), x: i32, y: i32) -> (i32, i32) {
    (x.min(work.right - width).max(work.left), y.min(work.bottom - height).max(work.top))
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

/// How much the letters cover of each pixel.
struct Text {
    width: i32,
    height: i32,
    cover: Vec<u8>,
}

impl Text {
    fn draw(osd: &Osd, px: i32) -> Result<Text> {
        let text = osd.text.trim_end().replace('\r', "").replace('\t', "    ");
        let lines: Vec<Vec<u16>> = text.split('\n').map(|l| l.encode_utf16().collect()).collect();
        // Measuring takes a drawing context; any bitmap has one.
        let probe = Bitmap::new(1, 1)?;
        let font = Font::new(&osd.font, px * OVERSAMPLE)?;
        let (widths, line_height) = font.select(probe.dc(), |dc| measure(dc, &lines));
        let width = even(widths.iter().copied().max().unwrap_or(0));
        let height = even(line_height * lines.len() as i32);
        if i64::from(width) * i64::from(height) > MAX_PIXELS * i64::from(OVERSAMPLE * OVERSAMPLE) {
            return Err(Error::new(ERROR_INVALID_DATA.to_hresult(), "the text is too large to show"));
        }
        let mut large = Bitmap::new(width, height)?;
        font.select(large.dc(), |dc| {
            for (i, (line, w)) in lines.iter().zip(&widths).enumerate() {
                let x = match osd.h_align {
                    HAlign::Left => 0,
                    HAlign::Center => (width - w) / 2,
                    HAlign::Right => width - w,
                };
                // SAFETY: draws into our own bitmap.
                let _ = unsafe { TextOutW(dc, x, i as i32 * line_height, line) };
            }
            // SAFETY: has GDI finish before the pixels are read.
            let _ = unsafe { GdiFlush() };
        });
        Ok(Text { width: width / OVERSAMPLE, height: height / OVERSAMPLE, cover: shrink(&mut large) })
    }
}

/// A length that can be averaged down, and is not nothing.
fn even(length: i32) -> i32 {
    (length.max(1) + OVERSAMPLE - 1) / OVERSAMPLE * OVERSAMPLE
}

/// The widths of lines and the height of one, in the context's font.
fn measure(dc: HDC, lines: &[Vec<u16>]) -> (Vec<i32>, i32) {
    let width = |line: &Vec<u16>| {
        let mut size = SIZE::default();
        // SAFETY: writes one SIZE.
        let _ = unsafe { GetTextExtentPoint32W(dc, line, &mut size) };
        size.cx
    };
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: writes one TEXTMETRICW.
    let _ = unsafe { GetTextMetricsW(dc, &mut metrics) };
    (lines.iter().map(width).collect(), metrics.tmHeight + metrics.tmExternalLeading)
}

/// Average blocks of pixels, white on black, into one cover value each.
fn shrink(large: &mut Bitmap) -> Vec<u8> {
    let n = OVERSAMPLE as usize;
    let (width, columns, rows) = (large.width(), large.width() / n, large.height() / n);
    let pixels = large.pixels();
    let mut cover = Vec::with_capacity(columns * rows);
    for y in 0..rows {
        for x in 0..columns {
            let rows = (0..n).map(|dy| &pixels[(y * n + dy) * width + x * n..][..n]);
            let sum: u32 = rows.flatten().map(|p| p & 0xFF).sum();
            cover.push((sum / (n * n) as u32) as u8);
        }
    }
    cover
}

struct Font(HFONT);

impl Font {
    /// The named font, or the one Windows' own messages are in.
    fn new(name: &str, px: i32) -> Result<Font> {
        let name = match name.trim() {
            "" => message_font(),
            // The longest name Windows takes.
            name => String::from_utf16_lossy(&name.encode_utf16().take(31).collect::<Vec<_>>()),
        };
        // SAFETY: plain font creation; freed on drop.
        let font = unsafe {
            CreateFontW(
                -px,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_TT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                u32::from(DEFAULT_PITCH.0 | FF_DONTCARE.0),
                &HSTRING::from(name),
            )
        };
        if font.is_invalid() { Err(Error::from_thread()) } else { Ok(Font(font)) }
    }

    /// Do something in a context that has this font, writing in white.
    fn select<T>(&self, dc: HDC, f: impl FnOnce(HDC) -> T) -> T {
        // SAFETY: a live context and font; the old font is put back.
        let old = unsafe {
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            SelectObject(dc, self.0.into())
        };
        let result = f(dc);
        // SAFETY: as above.
        unsafe { SelectObject(dc, old) };
        result
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: our font, selected nowhere any more.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

/// The name of the font of Windows' messages: one that suits its language.
fn message_font() -> String {
    let mut metrics =
        NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    // SAFETY: writes one NONCLIENTMETRICSW, whose size it carries.
    let got = unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            Some((&raw mut metrics).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let name = &metrics.lfMessageFont.lfFaceName;
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    if got.is_ok() && len > 0 { String::from_utf16_lossy(&name[..len]) } else { "Segoe UI".into() }
}

// ---------------------------------------------------------------------------
// The card
// ---------------------------------------------------------------------------

/// The measures of a card, shadow included.
struct Shape {
    width: i32,
    height: i32,
    /// Room for the shadow on every side.
    shadow: i32,
    /// Room between the card's edge and the text.
    pad: (i32, i32),
    radius: f32,
}

impl Shape {
    fn around(text: &Text, px: i32) -> Shape {
        let pad = (px * 9 / 10, px / 2);
        let shadow = (px * 3 / 4).clamp(8, 40);
        let (card_w, card_h) = (text.width + 2 * pad.0, text.height + 2 * pad.1);
        Shape {
            width: card_w + 2 * shadow,
            height: card_h + 2 * shadow,
            shadow,
            pad,
            radius: (px as f32 * 0.7).min(card_h as f32 / 2.0),
        }
    }

    /// How far a pixel is outside the card; negative inside.
    fn distance(&self, x: f32, y: f32) -> f32 {
        let half = |len: i32| (len - 2 * self.shadow) as f32 / 2.0 - self.radius;
        let dx = (x - self.width as f32 / 2.0).abs() - half(self.width);
        let dy = (y - self.height as f32 / 2.0).abs() - half(self.height);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - self.radius
    }

    fn paint(&self, bitmap: &mut Bitmap, text: &Text, color: Rgb) {
        let look = Look::for_text(color);
        let width = bitmap.width();
        let (text_x, text_y) = (self.shadow + self.pad.0, self.shadow + self.pad.1);
        let reach = self.shadow as f32;
        for (i, target) in bitmap.pixels().iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let edge = self.distance(cx, cy);
            // The shadow falls a little down and fades out over its reach.
            let near = (1.0 - self.distance(cx, cy - reach * 0.2).max(0.0) / (reach * 0.8)).max(0.0);
            let shadow = (near * near * 0.28 * 255.0) as u8;
            let card = (0.5 - edge).clamp(0.0, 1.0);
            let mut out = pixel([0; 3], shadow);
            if card > 0.0 {
                // A hairline just inside the edge lifts it off the background.
                let line = (1.0 - (edge + 1.0).abs()).clamp(0.0, 1.0);
                out = over(pixel(look.card, (card * look.opacity) as u8), out);
                out = over(pixel(look.line, (line * 40.0) as u8), out);
            }
            let (tx, ty) = (x as i32 - text_x, y as i32 - text_y);
            if (0..text.width).contains(&tx) && (0..text.height).contains(&ty) {
                let cover = text.cover[(ty * text.width + tx) as usize];
                out = over(pixel([color.0, color.1, color.2], cover), out);
            }
            *target = out;
        }
    }
}

/// One premultiplied pixel over another.
fn over(top: u32, bottom: u32) -> u32 {
    let rest = 255 - (top >> 24);
    let part = |shift: u32| {
        let below = (bottom >> shift & 0xFF) * rest;
        ((top >> shift & 0xFF) + (below + 127) / 255).min(255) << shift
    };
    part(24) | part(16) | part(8) | part(0)
}

struct Look {
    card: [u8; 3],
    line: [u8; 3],
    opacity: f32,
}

impl Look {
    /// A dark card, or a light one under text too dark to read on it.
    fn for_text(Rgb(r, g, b): Rgb) -> Look {
        let light = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        match light >= 80.0 {
            true => Look { card: [24, 27, 32], line: [255; 3], opacity: 240.0 },
            false => Look { card: [250, 251, 252], line: [0; 3], opacity: 244.0 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_scale_with_the_screen_and_the_text_size() {
        assert_eq!((font_px(36, 96, 100), font_px(36, 144, 100), font_px(36, 96, 150)), (48, 72, 72));
        assert_eq!(font_px(0, 96, 100), 1);
    }

    #[test]
    fn cards_stay_on_the_screen() {
        let work = Rect::new(0, 0, 1000, 800);
        assert_eq!(align(work, (200, 100), HAlign::Center, VAlign::Bottom), (400, 636));
        assert_eq!(align(work, (2000, 900), HAlign::Right, VAlign::Center), (0, 0));
        let monitor = Monitor { work, dpi: 96 };
        assert_eq!(beside(monitor, (200, 40), 100, 100), (120, 120));
        assert_eq!(beside(monitor, (200, 40), 990, 790), (770, 730));
    }

    #[test]
    fn a_card_is_drawn_with_its_text() {
        let osd = Osd { text: "Copy 复制".into(), size: 14, ..Osd::default() };
        let text = Text::draw(&osd, 24).unwrap();
        assert!(text.width > 60 && text.cover.contains(&255) && text.cover.contains(&0));
        let shape = Shape::around(&text, 24);
        let mut bitmap = Bitmap::new(shape.width, shape.height).unwrap();
        shape.paint(&mut bitmap, &text, Rgb(255, 255, 255));
        let (w, h) = (bitmap.width(), bitmap.height());
        let alpha = |p: u32| p >> 24;
        // Clear at the corner, shadow below, nearly solid inside.
        assert_eq!(alpha(bitmap.pixels()[0]), 0);
        let below = bitmap.pixels()[(h - shape.shadow as usize + 3) * w + w / 2];
        assert!((10..120).contains(&alpha(below)));
        assert!(alpha(bitmap.pixels()[(shape.shadow as usize + 3) * w + w / 2]) >= 239);
    }

    #[test]
    fn blending() {
        assert_eq!(over(0, 0x8040_2010), 0x8040_2010);
        assert_eq!(over(0xFF11_2233, 0x8040_2010), 0xFF11_2233);
        assert_eq!(over(pixel([255; 3], 128), pixel([0; 3], 255)), 0xFF80_8080);
    }
}
