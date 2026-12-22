//! Selbst gezeichnete Linien-Icons (16×16-Raster, skaliert auf das Zielrechteck).

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Picture,
    Slides,
    Span,
    Plus,
    Next,
    Prev,
    Check,
    Close,
    Reset,
    Turn,
    Mirror,
    Copy,
    Undo,
    Redo,
    Sun,
    Moon,
    Monitor,
    Menu,
    Open,
    Download,
    Arrange,
    Number,
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height()) / 16.0;
    let o = rect.center() - vec2(8.0, 8.0) * s;
    let t = |x: f32, y: f32| -> Pos2 { o + vec2(x, y) * s };
    let st = Stroke::new(1.5 * s.max(1.0), color);
    let line = |pts: &[(f32, f32)]| p.add(Shape::line(pts.iter().map(|&(x, y)| t(x, y)).collect(), st));
    let rrect = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        p.rect_stroke(Rect::from_min_size(t(x, y), vec2(w, h) * s), CornerRadius::same((r * s) as u8), st, StrokeKind::Middle)
    };
    match icon {
        Icon::Picture => {
            rrect(1.5, 2.5, 13.0, 11.0, 1.5);
            line(&[(2.0, 12.0), (6.0, 7.5), (9.0, 10.5), (11.0, 8.5), (14.0, 11.5)]);
            p.circle_filled(t(11.0, 5.7), 1.2 * s, color);
        }
        Icon::Slides => {
            rrect(1.5, 5.0, 10.0, 8.5, 1.2);
            line(&[(4.5, 2.5), (14.5, 2.5), (14.5, 10.5)]);
            line(&[(2.0, 12.0), (5.0, 8.5), (7.5, 11.0), (9.0, 9.5), (11.0, 11.5)]);
        }
        Icon::Span => {
            rrect(0.8, 4.0, 6.4, 7.0, 1.0);
            rrect(8.8, 4.0, 6.4, 7.0, 1.0);
            line(&[(3.0, 7.5), (13.0, 7.5)]);
            line(&[(4.6, 5.9), (3.0, 7.5), (4.6, 9.1)]);
            line(&[(11.4, 5.9), (13.0, 7.5), (11.4, 9.1)]);
        }
        Icon::Plus => {
            line(&[(8.0, 3.0), (8.0, 13.0)]);
            line(&[(3.0, 8.0), (13.0, 8.0)]);
        }
        Icon::Next => {
            p.add(Shape::convex_polygon(vec![t(3.0, 3.0), t(10.5, 8.0), t(3.0, 13.0)], color, Stroke::NONE));
            line(&[(12.5, 3.0), (12.5, 13.0)]);
        }
        Icon::Prev => {
            p.add(Shape::convex_polygon(vec![t(13.0, 3.0), t(5.5, 8.0), t(13.0, 13.0)], color, Stroke::NONE));
            line(&[(3.5, 3.0), (3.5, 13.0)]);
        }
        Icon::Reset | Icon::Turn => {
            // Kreispfeil; „Zurücksetzen“ gegen, „Drehen“ im Uhrzeigersinn
            let k = if icon == Icon::Turn { -1.0 } else { 1.0 };
            let pts = (0..=20).map(|i| {
                let a = -2.2 - i as f32 / 20.0 * 4.9;
                t(8.0 + k * 5.5 * a.cos(), 8.5 + 5.5 * a.sin())
            });
            p.add(Shape::line(pts.collect(), st));
            let f = |x: f32| 8.0 + k * (x - 8.0);
            line(&[(f(4.4), 0.8), (f(4.6), 4.2), (f(8.0), 4.4)]);
        }
        Icon::Mirror => {
            line(&[(8.0, 1.5), (8.0, 14.5)]);
            line(&[(5.5, 4.0), (5.5, 12.0), (1.0, 12.0), (5.5, 4.0)]);
            line(&[(10.5, 4.0), (10.5, 12.0), (15.0, 12.0), (10.5, 4.0)]);
        }
        Icon::Copy => {
            rrect(5.0, 5.0, 9.0, 9.0, 1.2);
            line(&[(2.0, 11.0), (2.0, 2.0), (11.0, 2.0)]);
        }
        Icon::Undo => {
            line(&[(5.0, 3.0), (2.0, 6.0), (5.0, 9.0)]);
            let mut pts = vec![t(2.0, 6.0), t(9.5, 6.0)];
            for i in 0..=12 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 12.0 * std::f32::consts::PI;
                pts.push(t(9.5 + 4.0 * a.cos(), 10.0 + 4.0 * a.sin()));
            }
            pts.push(t(7.0, 14.0));
            p.add(Shape::line(pts, st));
        }
        Icon::Redo => {
            line(&[(11.0, 3.0), (14.0, 6.0), (11.0, 9.0)]);
            let mut pts = vec![t(14.0, 6.0), t(6.5, 6.0)];
            for i in 0..=12 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 12.0 * std::f32::consts::PI;
                pts.push(t(6.5 - 4.0 * a.cos(), 10.0 + 4.0 * a.sin()));
            }
            pts.push(t(9.0, 14.0));
            p.add(Shape::line(pts, st));
        }
        Icon::Sun => {
            p.circle_stroke(t(8.0, 8.0), 3.0 * s, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([t(8.0, 8.0) + d * 5.0 * s, t(8.0, 8.0) + d * 7.0 * s], st);
            }
        }
        Icon::Moon => {
            // Sichel: Außenbogen eines Kreises, Innenbogen eines versetzten Kreises
            let (c1, r1) = (pos2(8.0, 8.0), 6.0f32);
            let (c2, r2) = (pos2(11.0, 5.0), 5.0f32);
            let mut pts = vec![];
            let n = 48;
            for i in 0..=n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                let q = c1 + vec2(a.cos(), a.sin()) * r1;
                if (q - c2).length() >= r2 {
                    pts.push((a, q));
                }
            }
            // Startpunkt so wählen, dass der Außenbogen zusammenhängt
            if let Some(k) = (1..pts.len()).find(|&k| pts[k].0 - pts[k - 1].0 > 0.2) {
                pts.rotate_left(k);
            }
            let mut poly: Vec<Pos2> = pts.iter().map(|(_, q)| t(q.x, q.y)).collect();
            if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
                let a0 = (last.1 - c2).angle();
                let mut a1 = (first.1 - c2).angle();
                while a1 > a0 {
                    a1 -= std::f32::consts::TAU;
                }
                // Richtung wählen, deren Bogen innerhalb des großen Kreises liegt
                let mid = (a0 + a1) / 2.0;
                if (c2 + vec2(mid.cos(), mid.sin()) * r2 - c1).length() > r1 {
                    a1 += std::f32::consts::TAU;
                }
                for i in 1..n {
                    let a = a0 + (a1 - a0) * i as f32 / n as f32;
                    let q = c2 + vec2(a.cos(), a.sin()) * r2;
                    poly.push(t(q.x, q.y));
                }
            }
            p.add(Shape::closed_line(poly, st));
        }
        Icon::Open => {
            // geöffneter Ordner
            line(&[(1.5, 13.0), (1.5, 3.5), (6.0, 3.5), (7.5, 5.0), (12.5, 5.0), (12.5, 7.0)]);
            line(&[(1.5, 13.0), (4.0, 7.0), (15.0, 7.0), (12.5, 13.0), (1.5, 13.0)]);
        }
        Icon::Check => {
            // Häkchen
            line(&[(2.5, 8.5), (6.5, 12.5), (13.5, 3.5)]);
        }
        Icon::Close => {
            // Kreuz
            line(&[(3.5, 3.5), (12.5, 12.5)]);
            line(&[(12.5, 3.5), (3.5, 12.5)]);
        }
        Icon::Download => {
            // Pfeil nach unten in eine Ablage
            line(&[(8.0, 1.5), (8.0, 10.0)]);
            line(&[(4.5, 6.5), (8.0, 10.0), (11.5, 6.5)]);
            line(&[(2.0, 11.0), (2.0, 14.0), (14.0, 14.0), (14.0, 11.0)]);
        }
        Icon::Arrange => {
            // Vierfachpfeil
            line(&[(8.0, 1.5), (8.0, 14.5)]);
            line(&[(1.5, 8.0), (14.5, 8.0)]);
            line(&[(6.0, 3.5), (8.0, 1.5), (10.0, 3.5)]);
            line(&[(6.0, 12.5), (8.0, 14.5), (10.0, 12.5)]);
            line(&[(3.5, 6.0), (1.5, 8.0), (3.5, 10.0)]);
            line(&[(12.5, 6.0), (14.5, 8.0), (12.5, 10.0)]);
        }
        Icon::Number => {
            // Monitor mit „1“
            rrect(1.5, 2.0, 13.0, 10.0, 1.2);
            line(&[(6.8, 5.2), (8.3, 4.2), (8.3, 9.8)]);
            line(&[(5.5, 14.5), (10.5, 14.5)]);
        }
        Icon::Menu => {
            line(&[(2.0, 4.0), (14.0, 4.0)]);
            line(&[(2.0, 8.0), (14.0, 8.0)]);
            line(&[(2.0, 12.0), (14.0, 12.0)]);
        }
        Icon::Monitor => {
            // Bildschirm mit Fuß, linke Hälfte gefüllt (= hell/dunkel automatisch), wie in my_Magic
            rrect(1.0, 2.0, 14.0, 9.0, 1.5);
            p.rect_filled(Rect::from_min_max(t(2.2, 3.2), t(6.8, 9.8)), CornerRadius::same((0.5 * s).max(1.0) as u8), color);
            line(&[(8.0, 11.0), (8.0, 13.5)]);
            line(&[(4.5, 14.0), (11.5, 14.0)]);
        }
    }
}

/// App-Symbol als RGBA: blaues abgerundetes Quadrat (wie StartFolge) mit zwei Monitoren,
/// über die sich eine Landschaft zieht.
pub fn app_icon_rgba(n: u32) -> (Vec<u8>, u32) {
    const SS: u32 = 4;
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    let inside = |x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, rad: f32| {
        let (cx, cy) = (x.clamp(l + rad, r - rad), y.clamp(t + rad, b - rad));
        (x - cx).hypot(y - cy) <= rad
    };
    let color = |x: f32, y: f32| -> Option<[f32; 3]> {
        if !inside(x, y, 0.0, 0.0, 64.0, 64.0, 14.0) {
            return None;
        }
        let screen = inside(x, y, 8.0, 17.0, 34.0, 45.0, 3.0) || inside(x, y, 37.0, 22.0, 56.0, 45.0, 3.0);
        Some(if screen {
            let hill = 39.0 - 12.0 * (1.0 - ((x - 26.0) / 15.0).abs()).max(0.0) - 9.0 * (1.0 - ((x - 46.0) / 12.0).abs()).max(0.0);
            if y > hill {
                [76.0, 194.0, 255.0]
            } else if (x - 48.0).hypot(y - 28.5) < 3.0 {
                [255.0, 200.0, 60.0]
            } else {
                [255.0; 3]
            }
        } else if (inside(x, y, 15.0, 48.0, 27.0, 51.0, 1.2)) || inside(x, y, 41.0, 48.0, 52.0, 51.0, 1.2) {
            [255.0; 3]
        } else {
            [0.0, 95.0, 184.0]
        })
    };
    for y in 0..n {
        for x in 0..n {
            let (mut sum, mut a) = ([0.0f32; 3], 0.0f32);
            for k in 0..SS * SS {
                let f = |v: u32, o: u32| (v as f32 + (o as f32 + 0.5) / SS as f32) * 64.0 / n as f32;
                if let Some(c) = color(f(x, k % SS), f(y, k / SS)) {
                    a += 1.0;
                    (0..3).for_each(|i| sum[i] += c[i]);
                }
            }
            if a > 0.0 {
                let i = ((y * n + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[(sum[0] / a) as u8, (sum[1] / a) as u8, (sum[2] / a) as u8, (a * 255.0 / (SS * SS) as f32) as u8]);
            }
        }
    }
    (rgba, n)
}
