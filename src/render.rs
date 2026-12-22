//! Fertiges Hintergrundbild je Monitor in dessen exakter Auflösung berechnen.

use crate::geometry::{self, R};
use crate::model::{Adj, Fit, Layer, MonFrame};
use fast_image_resize as fir;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage};
use std::path::Path;

pub const EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff", "jfif"];

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Bild laden; Kamera-Ausrichtung (EXIF), Drehung und Spiegelung sind danach eingerechnet.
pub fn load(path: &Path, turns: u8, mirror: bool) -> Result<RgbaImage, String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.file_name().unwrap_or_default().to_string_lossy());
    let rd = ImageReader::open(path).map_err(|e| err(&e))?.with_guessed_format().map_err(|e| err(&e))?;
    let mut dec = rd.into_decoder().map_err(|e| err(&e))?;
    let o = dec.orientation().ok();
    let mut img = DynamicImage::from_decoder(dec).map_err(|e| err(&e))?;
    if let Some(o) = o {
        img.apply_orientation(o);
    }
    let img = match turns % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    };
    let img = if mirror { img.fliph() } else { img };
    if img.width() == 0 || img.height() == 0 {
        return Err(err(&t!("leeres Bild", "empty image")));
    }
    Ok(img.into_rgba8())
}

/// Ausschnitt `crop` (Pixel im Quellbild) auf `w`×`h` skalieren
fn scale(src: &RgbaImage, crop: R, w: u32, h: u32) -> Result<RgbaImage, String> {
    let mut out = RgbaImage::new(w, h);
    let (sw, sh) = (src.width() as f64, src.height() as f64);
    // Rundungsreste dürfen nicht über den Bildrand hinausragen
    let (x, y) = (crop.x.clamp(0.0, sw - 1e-3), crop.y.clamp(0.0, sh - 1e-3));
    let (cw, ch) = (crop.w.clamp(1e-3, sw - x), crop.h.clamp(1e-3, sh - y));
    let o = fir::ResizeOptions::new().crop(x, y, cw, ch).resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3));
    fir::Resizer::new().resize(src, &mut out, &o).map_err(|e| e.to_string())?;
    Ok(out)
}

fn blit(canvas: &mut RgbaImage, img: &RgbaImage, x0: i64, y0: i64, clip: (i64, i64, i64, i64), light: u8) {
    for y in y0.max(clip.1)..(y0 + img.height() as i64).min(clip.3) {
        for x in x0.max(clip.0)..(x0 + img.width() as i64).min(clip.2) {
            let mut s = img.get_pixel((x - x0) as u32, (y - y0) as u32).0;
            if light < 255 {
                for c in &mut s[..3] {
                    *c = ((*c as u32 * light as u32 + 127) / 255) as u8;
                }
            }
            let d = canvas.get_pixel_mut(x as u32, y as u32);
            if s[3] == 255 {
                *d = Rgba(s);
            } else if s[3] > 0 {
                let a = s[3] as u32;
                for (d, s) in d.0.iter_mut().zip(s).take(3) {
                    *d = ((s as u32 * a + *d as u32 * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
}

/// Ebene auf die Leinwand eines Monitors zeichnen
pub fn draw(canvas: &mut RgbaImage, img: &RgbaImage, area: R, l: &Layer) -> Result<(), String> {
    let mf = l.frame_for("");
    // Rahmen: den Bildbereich nach innen verkleinern, das Bild zuerst, dann den Rahmen darüber.
    let f = (mf.frame as f64).min(area.w / 2.0 - 1.0).min(area.h / 2.0 - 1.0).max(0.0);
    let inner = if f > 0.0 { R::new(area.x + f, area.y + f, area.w - 2.0 * f, area.h - 2.0 * f) } else { area };
    if l.fill {
        paint_fill(canvas, inner, l.frame_a, l.frame_b, l.frame_grad, l.frame_vert);
    } else {
        let adjusted;
        let src = if l.adj.is_id() {
            img
        } else {
            let mut c = img.clone();
            adjust(&mut c, &l.adj);
            adjusted = c;
            &adjusted
        };
        draw_inner(canvas, src, inner, l)?;
    }
    if mf.frame > 0 {
        if mf.round == 0 && mf.shadow == 0 {
            paint_ring(canvas, area, inner, mf.frame_a, mf.frame_b, mf.frame_grad, mf.frame_vert);
        } else {
            paint_frame_round(canvas, area, inner, &mf, None);
        }
    }
    Ok(())
}

/// Dünne Trennlinien der FancyZones (x, y, w, h als Anteil) auf das fertige Bild zeichnen.
pub fn zone_lines(canvas: &mut RgbaImage, zones: &[[f32; 4]], color: [u8; 3], width: u32) {
    let (w, h) = (canvas.width() as f64, canvas.height() as f64);
    // 0 = automatisch nach Monitorgröße
    let t = if width == 0 { (w.min(h) / 500.0).round().max(2.0) as i64 } else { width as i64 };
    let col = Rgba([color[0], color[1], color[2], 255]);
    let mut bar = |x0: i64, y0: i64, x1: i64, y1: i64| {
        for y in y0.max(0)..y1.min(canvas.height() as i64) {
            for x in x0.max(0)..x1.min(canvas.width() as i64) {
                canvas.put_pixel(x as u32, y as u32, col);
            }
        }
    };
    for z in zones {
        let x0 = (z[0] as f64 * w).round() as i64;
        let y0 = (z[1] as f64 * h).round() as i64;
        let x1 = ((z[0] + z[2]) as f64 * w).round() as i64;
        let y1 = ((z[1] + z[3]) as f64 * h).round() as i64;
        bar(x0, y0, x1, y0 + t); // oben
        bar(x0, y1 - t, x1, y1); // unten
        bar(x0, y0, x0 + t, y1); // links
        bar(x1 - t, y0, x1, y1); // rechts
    }
}

/// Bereich mit einer Farbe oder einem Verlauf füllen (Farbfläche).
pub fn paint_fill(canvas: &mut RgbaImage, area: R, a: [u8; 3], b: [u8; 3], grad: bool, vert: bool) {
    let (cw, ch) = (canvas.width() as i64, canvas.height() as i64);
    let x0 = (area.x.floor() as i64).max(0);
    let y0 = (area.y.floor() as i64).max(0);
    let x1 = ((area.x + area.w).ceil() as i64).min(cw);
    let y1 = ((area.y + area.h).ceil() as i64).min(ch);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = frame_color(a, b, grad, vert, x as f64 + 0.5, y as f64 + 0.5, area);
            canvas.put_pixel(x as u32, y as u32, c);
        }
    }
}

/// Gesamtbild (über mehrere Monitore) auf einen Monitor zeichnen: das Bild läuft
/// durchgehend weiter, der Rahmen liegt aber um **diesen** Monitor – je Monitor eigen.
pub fn draw_span(canvas: &mut RgbaImage, img: &RgbaImage, area: R, l: &Layer, mf: &MonFrame, bg: [u8; 3]) -> Result<(), String> {
    if l.fill {
        let whole = R::new(0.0, 0.0, canvas.width() as f64, canvas.height() as f64);
        paint_fill(canvas, whole, l.frame_a, l.frame_b, l.frame_grad, l.frame_vert);
    } else {
        let adjusted;
        let src = if l.adj.is_id() {
            img
        } else {
            let mut c = img.clone();
            adjust(&mut c, &l.adj);
            adjusted = c;
            &adjusted
        };
        draw_inner(canvas, src, area, l)?;
    }
    if mf.frame > 0 {
        let (cw, ch) = (canvas.width() as f64, canvas.height() as f64);
        let f = (mf.frame as f64).min(cw / 2.0 - 1.0).min(ch / 2.0 - 1.0).max(0.0);
        if f > 0.0 {
            let outer = R::new(0.0, 0.0, cw, ch);
            let inner = R::new(f, f, cw - 2.0 * f, ch - 2.0 * f);
            if mf.round == 0 && mf.shadow == 0 {
                paint_ring(canvas, outer, inner, mf.frame_a, mf.frame_b, mf.frame_grad, mf.frame_vert);
            } else {
                paint_frame_round(canvas, outer, inner, mf, Some(bg));
            }
        }
    }
    Ok(())
}

/// Zeichnet das Bild in `area` (ohne Rahmen).
fn draw_inner(canvas: &mut RgbaImage, img: &RgbaImage, area: R, l: &Layer) -> Result<(), String> {
    let screen = R::new(0.0, 0.0, canvas.width() as f64, canvas.height() as f64);
    let Some(clip) = area.intersect(screen) else { return Ok(()) };
    if l.backdrop() {
        draw_inner(canvas, &blurred(img), area, &behind(l))?;
    }
    let px = |r: R| (r.x.round() as i64, r.y.round() as i64, (r.x + r.w).round() as i64, (r.y + r.h).round() as i64);
    let c = px(clip);
    let dst = geometry::place((img.width() as f64, img.height() as f64), area, l);
    let whole = R::new(0.0, 0.0, img.width() as f64, img.height() as f64);
    if l.fit == Fit::Tile {
        let (w, h) = (dst.w.round().max(1.0) as i64, dst.h.round().max(1.0) as i64);
        // Eine Kachel nie größer als nötig berechnen: dann wie ein einzelnes Bild behandeln
        if w < 16384 && h < 16384 {
            let tile = scale(img, whole, w as u32, h as u32)?;
            let start = |o: f64, n: i64, c0: i64| c0 - (c0 - o.round() as i64).rem_euclid(n);
            let mut y = start(dst.y, h, c.1);
            while y < c.3 {
                let mut x = start(dst.x, w, c.0);
                while x < c.2 {
                    blit(canvas, &tile, x, y, c, l.light());
                    x += w;
                }
                y += h;
            }
            return Ok(());
        }
    }
    let Some(vis) = dst.intersect(clip) else { return Ok(()) };
    let v = px(vis);
    let (w, h) = (v.2 - v.0, v.3 - v.1);
    if w <= 0 || h <= 0 {
        return Ok(());
    }
    let (fx, fy) = (img.width() as f64 / dst.w, img.height() as f64 / dst.h);
    let crop = R::new((v.0 as f64 - dst.x) * fx, (v.1 as f64 - dst.y) * fy, w as f64 * fx, h as f64 * fy);
    let part = scale(img, crop, w as u32, h as u32)?;
    blit(canvas, &part, v.0, v.1, c, l.light());
    Ok(())
}

/// Ebene, mit der das unscharfe Bild hinter dem eigentlichen gezeichnet wird
pub fn behind(l: &Layer) -> Layer {
    Layer { fit: Fit::Cover, zoom: 1.0, align: [0.0; 2], blur: false, ..l.clone() }
}

/// Farbe des Rahmens an einer Stelle – fest oder als Verlauf über `area`.
fn frame_color(a: [u8; 3], b: [u8; 3], grad: bool, vert: bool, x: f64, y: f64, area: R) -> Rgba<u8> {
    if !grad {
        return Rgba([a[0], a[1], a[2], 255]);
    }
    let t = if vert { (y - area.y) / area.h.max(1.0) } else { (x - area.x) / area.w.max(1.0) };
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round().clamp(0.0, 255.0) as u8;
    Rgba([mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]), 255])
}

/// Den Rahmenring (area ohne inner) auf der Leinwand füllen.
fn paint_ring(canvas: &mut RgbaImage, area: R, inner: R, a: [u8; 3], b: [u8; 3], grad: bool, vert: bool) {
    let screen = R::new(0.0, 0.0, canvas.width() as f64, canvas.height() as f64);
    let Some(ar) = area.intersect(screen) else { return };
    let (x0, y0) = (ar.x.round() as i64, ar.y.round() as i64);
    let (x1, y1) = ((ar.x + ar.w).round() as i64, (ar.y + ar.h).round() as i64);
    let (ix0, iy0) = (inner.x.round() as i64, inner.y.round() as i64);
    let (ix1, iy1) = ((inner.x + inner.w).round() as i64, (inner.y + inner.h).round() as i64);
    let (cw, ch) = (canvas.width() as i64, canvas.height() as i64);
    for y in y0.max(0)..y1.min(ch) {
        let in_y = y >= iy0 && y < iy1;
        for x in x0.max(0)..x1.min(cw) {
            if in_y && x >= ix0 && x < ix1 {
                continue; // der Bildbereich bleibt frei
            }
            canvas.put_pixel(x as u32, y as u32, frame_color(a, b, grad, vert, x as f64, y as f64, area));
        }
    }
}

/// Vorzeichenbehafteter Abstand zu einer abgerundeten Box (negativ innen).
fn rrect_sdf(px: f64, py: f64, rect: R, r: f64) -> f64 {
    let r = r.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
    let cx = rect.x + rect.w / 2.0;
    let cy = rect.y + rect.h / 2.0;
    let qx = (px - cx).abs() - (rect.w / 2.0 - r);
    let qy = (py - cy).abs() - (rect.h / 2.0 - r);
    (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r
}

/// Eine Farbe mit Deckung `a` (0…1) über ein Leinwandpixel legen.
fn over(d: &mut Rgba<u8>, c: [u8; 3], a: f64) {
    let a = a.clamp(0.0, 1.0);
    for (d, s) in d.0.iter_mut().zip(c).take(3) {
        *d = (s as f64 * a + *d as f64 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
    }
}

/// Rahmen mit abgerundeten Ecken und optionalem Innenschatten über das schon
/// gezeichnete Bild legen. `bg` nur beim Gesamtbild: füllt die abgerundeten
/// Außenecken wieder mit der Hintergrundfarbe (sonst bleibt dort das Bild stehen).
fn paint_frame_round(canvas: &mut RgbaImage, outer: R, inner: R, mf: &MonFrame, bg: Option<[u8; 3]>) {
    const SHADOW_MAX: f64 = 0.55;
    let ro = (mf.round as f64).min(outer.w / 2.0).min(outer.h / 2.0);
    let ri = (ro - mf.frame as f64).max(0.0).min(inner.w / 2.0).min(inner.h / 2.0);
    let shadow = mf.shadow as f64;
    let (cw, ch) = (canvas.width() as i64, canvas.height() as i64);
    let x0 = (outer.x.floor() as i64).max(0);
    let y0 = (outer.y.floor() as i64).max(0);
    let x1 = ((outer.x + outer.w).ceil() as i64).min(cw);
    let y1 = ((outer.y + outer.h).ceil() as i64).min(ch);
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
            let cov_out = (0.5 - rrect_sdf(fx, fy, outer, ro)).clamp(0.0, 1.0);
            let d = canvas.get_pixel_mut(x as u32, y as u32);
            if cov_out <= 0.0 {
                if let Some(bg) = bg {
                    *d = Rgba([bg[0], bg[1], bg[2], 255]);
                }
                continue;
            }
            let si = rrect_sdf(fx, fy, inner, ri);
            let cov_in = (0.5 - si).clamp(0.0, 1.0);
            // Außenkante zum Hintergrund überblenden (nur Gesamtbild: Bild aus der Ecke nehmen)
            if let Some(bg) = bg
                && cov_out < 1.0
            {
                over(d, bg, 1.0 - cov_out);
            }
            // Innenschatten: Bild nahe der Innenkante abdunkeln
            if shadow > 0.0 && cov_in > 0.0 {
                let dist = -si;
                if dist < shadow {
                    let k = SHADOW_MAX * (1.0 - dist / shadow);
                    for c in &mut d.0[..3] {
                        *c = (*c as f64 * (1.0 - k)).round() as u8;
                    }
                }
            }
            let fcov = (cov_out - cov_in).clamp(0.0, 1.0);
            if fcov > 0.0 {
                let c = frame_color(mf.frame_a, mf.frame_b, mf.frame_grad, mf.frame_vert, fx, fy, outer);
                over(d, [c.0[0], c.0[1], c.0[2]], fcov);
            }
        }
    }
}

/// Bildanpassungen anwenden: Helligkeit, Kontrast, Sättigung/Graustufen, Tönung, Vignette.
pub fn adjust(img: &mut RgbaImage, a: &Adj) {
    if a.is_id() {
        return;
    }
    let (w, h) = (img.width() as f32, img.height() as f32);
    let bright = a.bright as f32 / 100.0; // −1 … 1
    let cf = {
        let c = (a.contrast as f32 / 100.0).clamp(-0.95, 0.95);
        (1.0 + c) / (1.0 - c)
    };
    let sat = (a.saturate as f32 / 100.0 + 1.0).clamp(0.0, 2.0); // 0 = Graustufen
    let (tr, tg, tb) = (a.tint[0] as f32 / 255.0, a.tint[1] as f32 / 255.0, a.tint[2] as f32 / 255.0);
    let ta = a.tint_amt as f32 / 100.0;
    let vig = a.vignette as f32 / 100.0;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let maxd = (cx * cx + cy * cy).sqrt().max(1.0);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let mut c = [p.0[0] as f32 / 255.0, p.0[1] as f32 / 255.0, p.0[2] as f32 / 255.0];
        for v in &mut c {
            *v = (*v + bright).clamp(0.0, 1.0); // Helligkeit
            *v = ((*v - 0.5) * cf + 0.5).clamp(0.0, 1.0); // Kontrast
        }
        if sat != 1.0 {
            let lum = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
            for v in &mut c {
                *v = (lum + (*v - lum) * sat).clamp(0.0, 1.0);
            }
        }
        if ta > 0.0 {
            // Tönung: Kanäle Richtung Tönungsfarbe multiplizieren (erhält Struktur)
            c[0] *= 1.0 - ta + tr * ta;
            c[1] *= 1.0 - ta + tg * ta;
            c[2] *= 1.0 - ta + tb * ta;
        }
        if vig > 0.0 {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let d = (dx * dx + dy * dy).sqrt() / maxd;
            let k = 1.0 - vig * ((d - 0.45) / 0.55).clamp(0.0, 1.0).powi(2);
            for v in &mut c {
                *v *= k;
            }
        }
        for (d, v) in p.0.iter_mut().zip(c) {
            *d = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
}

/// Kleine, stark weichgezeichnete Fassung zum Hochskalieren
pub fn blurred(img: &RgbaImage) -> RgbaImage {
    image::imageops::blur(&thumbnail(img, 96), 3.0)
}

/// Verkleinerte Fassung für die Vorschau
pub fn thumbnail(img: &RgbaImage, max: u32) -> RgbaImage {
    let k = (max as f64 / img.width().max(img.height()) as f64).min(1.0);
    let (w, h) = ((img.width() as f64 * k).round().max(1.0), (img.height() as f64 * k).round().max(1.0));
    scale(img, R::new(0.0, 0.0, img.width() as f64, img.height() as f64), w as u32, h as u32).unwrap_or_else(|_| img.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// links rot, rechts blau
    fn two() -> RgbaImage {
        RgbaImage::from_fn(200, 100, |x, _| if x < 100 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) })
    }
    fn canvas(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 255]))
    }
    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);
    const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

    #[test]
    fn grayscale_removes_color() {
        let mut img = two();
        adjust(&mut img, &Adj { saturate: -100, ..Default::default() });
        let p = img.get_pixel(10, 10).0;
        // Graustufen: alle Kanäle gleich
        assert_eq!(p[0], p[1]);
        assert_eq!(p[1], p[2]);
    }

    #[test]
    fn color_fill_paints_area() {
        let l = Layer { fill: true, frame_a: [10, 200, 30], monitor: "x".into(), ..Default::default() };
        let mut c = canvas(60, 40);
        draw(&mut c, &RgbaImage::new(1, 1), R::new(0.0, 0.0, 60.0, 40.0), &l).unwrap();
        assert_eq!(c.get_pixel(30, 20).0, [10, 200, 30, 255]);
    }

    #[test]
    fn zone_lines_mark_borders() {
        let mut c = canvas(100, 100);
        zone_lines(&mut c, &[[0.0, 0.0, 0.5, 1.0]], [255, 255, 0], 0);
        // Rechte Kante der Zone bei x≈50 bekommt eine Linie
        assert_eq!(c.get_pixel(49, 50).0, [255, 255, 0, 255]);
        // Mitte der Zone bleibt unberührt (Hintergrund)
        assert_eq!(c.get_pixel(25, 50).0, [0, 0, 0, 255]);
    }

    #[test]
    fn span_splits_across_monitors() {
        // Gesamtbild 400×200 über zwei Monitore 200×200: links ganz rot, rechts ganz blau
        for (off, want) in [(0.0, RED), (-200.0, BLUE)] {
            let mut c = canvas(200, 200);
            draw(&mut c, &two(), R::new(off, 0.0, 400.0, 200.0), &Layer::default()).unwrap();
            for (x, y) in [(5, 0), (190, 199), (100, 100)] {
                assert_eq!(*c.get_pixel(x, y), want);
            }
        }
    }

    #[test]
    fn alignment_and_background() {
        let l = Layer { align: [-1.0, 0.0], ..Default::default() };
        let mut c = canvas(100, 100);
        draw(&mut c, &two(), R::new(0.0, 0.0, 100.0, 100.0), &l).unwrap();
        assert_eq!(*c.get_pixel(90, 50), RED);
        let l = Layer { fit: Fit::Contain, ..Default::default() };
        let mut c = canvas(100, 100);
        draw(&mut c, &two(), R::new(0.0, 0.0, 100.0, 100.0), &l).unwrap();
        assert_eq!((*c.get_pixel(50, 10), *c.get_pixel(10, 50), *c.get_pixel(90, 50)), (BLACK, RED, BLUE));
    }

    #[test]
    fn dimming_and_blurred_border() {
        let l = Layer { fit: Fit::Contain, blur: true, monitor: "x".into(), ..Default::default() };
        let mut c = canvas(200, 200);
        draw(&mut c, &two(), R::new(0.0, 0.0, 200.0, 200.0), &l).unwrap();
        // Bild in der Mitte scharf, Rand oben gefüllt und an der Farbgrenze weich
        assert_eq!(c.get_pixel(10, 100).0, [255, 0, 0, 255]);
        assert!(c.get_pixel(5, 5).0[0] > 240 && c.get_pixel(195, 195).0[2] > 240);
        let m = c.get_pixel(100, 10).0;
        assert!(m[0] > 60 && m[2] > 60, "{m:?}");
        draw(&mut c, &two(), R::new(0.0, 0.0, 200.0, 200.0), &Layer { dim: 0.4, ..l }).unwrap();
        assert_eq!(c.get_pixel(10, 100).0, [153, 0, 0, 255]);
    }

    #[test]
    fn frame_around_image() {
        // Grüner Rahmen, 20 px breit, Bild füllt den Rest
        let green = [0, 200, 0];
        let l = Layer { fit: Fit::Stretch, frame: 20, frame_a: green, ..Default::default() };
        let mut c = canvas(200, 200);
        draw(&mut c, &two(), R::new(0.0, 0.0, 200.0, 200.0), &l).unwrap();
        // Ring ringsum grün
        for (x, y) in [(0, 0), (199, 0), (0, 199), (199, 199), (100, 5), (5, 100)] {
            assert_eq!(c.get_pixel(x, y).0, [0, 200, 0, 255], "Rahmen bei {x},{y}");
        }
        // innen das Bild (links rot, rechts blau)
        assert_eq!(c.get_pixel(50, 100).0, [255, 0, 0, 255]);
        assert_eq!(c.get_pixel(150, 100).0, [0, 0, 255, 255]);
        // Waagerechter Verlauf von Schwarz nach Weiß
        let g = Layer { frame_grad: true, frame_a: [0, 0, 0], frame_b: [255, 255, 255], ..l };
        let mut c2 = canvas(200, 200);
        draw(&mut c2, &two(), R::new(0.0, 0.0, 200.0, 200.0), &g).unwrap();
        assert!(c2.get_pixel(0, 0).0[0] < 20 && c2.get_pixel(199, 0).0[0] > 235);
    }

    #[test]
    fn span_frame_wraps_each_monitor() {
        // Gesamtbild 400×200 über zwei Monitore 200×200, je Monitor 20 px grüner Rahmen.
        let green = [0, 200, 0];
        let mf = MonFrame { frame: 20, frame_a: green, ..Default::default() };
        for (off, inner_want) in [(0.0, RED), (-200.0, BLUE)] {
            let mut c = canvas(200, 200);
            draw_span(&mut c, &two(), R::new(off, 0.0, 400.0, 200.0), &Layer::default(), &mf, [0, 0, 0]).unwrap();
            // Rahmen rings um DIESEN Monitor (auch an der inneren Kante zum Nachbarn)
            for (x, y) in [(0, 0), (199, 0), (0, 199), (199, 199), (100, 5), (5, 100), (195, 100)] {
                assert_eq!(c.get_pixel(x, y).0, [0, 200, 0, 255], "Rahmen bei {x},{y} (off {off})");
            }
            // innen läuft das Bild durchgehend weiter
            assert_eq!(*c.get_pixel(100, 100), inner_want);
        }
        // Ohne Rahmen (frame 0) bleibt das Bild unberührt bis zum Rand
        let mut c = canvas(200, 200);
        draw_span(&mut c, &two(), R::new(0.0, 0.0, 400.0, 200.0), &Layer::default(), &MonFrame::default(), [0, 0, 0]).unwrap();
        assert_eq!(*c.get_pixel(0, 0), RED);
    }

    #[test]
    fn rounded_frame_cuts_corner_to_background() {
        // Großer Eckenradius: die äußerste Ecke zeigt den Hintergrund (Gesamtbild).
        let mf = MonFrame { frame: 10, frame_a: [0, 200, 0], round: 60, ..Default::default() };
        let mut c = canvas(200, 200);
        draw_span(&mut c, &two(), R::new(0.0, 0.0, 400.0, 200.0), &Layer::default(), &mf, [7, 8, 9]).unwrap();
        // Ecke = Hintergrund, Kantenmitte = Rahmen, Mitte = Bild (linke Hälfte rot)
        assert_eq!(c.get_pixel(0, 0).0, [7, 8, 9, 255], "Ecke Hintergrund");
        assert_eq!(c.get_pixel(100, 0).0, [0, 200, 0, 255], "Kantenmitte Rahmen");
        assert_eq!(*c.get_pixel(60, 100), RED, "Mitte Bild");
        // Nicht-Gesamtbild: runde Ecke zeigt den unberührten Hintergrund der Leinwand
        let mut c2 = canvas(200, 200);
        let g = Layer { frame: 10, frame_a: [0, 200, 0], frame_round: 60, ..Default::default() };
        draw(&mut c2, &two(), R::new(0.0, 0.0, 200.0, 200.0), &g).unwrap();
        assert_eq!(*c2.get_pixel(0, 0), BLACK, "Ecke Leinwand-Hintergrund");
        assert_eq!(c2.get_pixel(100, 0).0, [0, 200, 0, 255], "Kantenmitte Rahmen");
    }

    #[test]
    fn zone_never_paints_outside() {
        for fit in Fit::ALL {
            let l = Layer { fit, zoom: 1.7, ..Default::default() };
            let mut c = canvas(300, 100);
            draw(&mut c, &two(), R::new(100.0, 10.0, 80.0, 50.0), &l).unwrap();
            for (x, y, p) in c.enumerate_pixels() {
                if !(100..180).contains(&x) || !(10..60).contains(&y) {
                    assert_eq!(*p, BLACK, "{fit:?} {x},{y}");
                }
            }
            assert_ne!(*c.get_pixel(140 + 20, 35), BLACK);
        }
    }

    #[test]
    fn tiles_repeat() {
        let l = Layer { fit: Fit::Tile, zoom: 0.1, align: [-1.0, -1.0], ..Default::default() };
        let mut c = canvas(100, 40);
        draw(&mut c, &two(), R::new(0.0, 0.0, 100.0, 40.0), &l).unwrap();
        for k in 0..5 {
            assert_eq!(*c.get_pixel(k * 20 + 4, 5 + (k % 4) * 10), RED);
            assert_eq!(*c.get_pixel(k * 20 + 15, 5 + (k % 4) * 10), BLUE);
        }
    }

    #[test]
    fn extreme_values_do_not_panic() {
        let img = RgbaImage::from_pixel(1, 3000, RED);
        for fit in Fit::ALL {
            for zoom in [0.0, 0.05, 1.0, 20.0] {
                for a in [-1.0, 0.3, 1.0] {
                    let mut c = canvas(64, 37);
                    draw(&mut c, &img, R::new(-13.3, -7.7, 111.1, 90.9), &Layer { fit, zoom, align: [a, a], ..Default::default() }).unwrap();
                }
            }
        }
    }

    #[test]
    fn turning_and_mirroring() {
        let d = std::env::temp_dir().join(format!("wandwerk-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.png");
        two().save(&f).unwrap();
        let r = load(&f, 1, false).unwrap();
        assert_eq!((r.dimensions(), *r.get_pixel(5, 5)), ((100, 200), RED));
        assert_eq!(*load(&f, 0, true).unwrap().get_pixel(0, 0), BLUE);
        std::fs::write(&f, b"kaputt").unwrap();
        assert!(load(&f, 0, false).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}
