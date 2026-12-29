//! Crisp vector geometric icon renderer for Direct2D (resolution-independent at any DPI).

use super::d2d::GpuEngine;
use crate::math::Color;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::ID2D1PathGeometry;
use windows_numerics::Vector2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconGlyph {
    Note,
    Play,
    Pause,
    Next,
    Prev,
    Speaker,
    Muted,
    Mixer,
    Timer,
    Folder,
    Clipboard,
    System,
    Bell,
    Settings,
    Lock,
    Mic,
    Cam,
    Bolt,
    Pin,
    Copy,
    Close,
}

fn fill_poly(g: &GpuEngine, pts: &[(f32, f32)], color: Color) {
    if pts.len() < 3 || color.a <= 0.002 {
        return;
    }
    unsafe {
        let Ok(p) = g.d2d_factory.CreatePathGeometry() else {
            return;
        };
        let path: ID2D1PathGeometry = p.into();
        let Ok(sink) = path.Open() else {
            return;
        };
        sink.BeginFigure(
            Vector2 {
                x: pts[0].0,
                y: pts[0].1,
            },
            D2D1_FIGURE_BEGIN_FILLED,
        );
        for &(x, y) in &pts[1..] {
            sink.AddLine(Vector2 { x, y });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        if sink.Close().is_ok() {
            g.set_brush(color);
            g.dc.FillGeometry(&path, &g.solid, None);
        }
    }
}

fn stroke_poly(g: &GpuEngine, pts: &[(f32, f32)], closed: bool, w: f32, color: Color) {
    if pts.len() < 2 || color.a <= 0.002 {
        return;
    }
    unsafe {
        let Ok(p) = g.d2d_factory.CreatePathGeometry() else {
            return;
        };
        let path: ID2D1PathGeometry = p.into();
        let Ok(sink) = path.Open() else {
            return;
        };
        sink.BeginFigure(
            Vector2 {
                x: pts[0].0,
                y: pts[0].1,
            },
            D2D1_FIGURE_BEGIN_HOLLOW,
        );
        for &(x, y) in &pts[1..] {
            sink.AddLine(Vector2 { x, y });
        }
        sink.EndFigure(if closed {
            D2D1_FIGURE_END_CLOSED
        } else {
            D2D1_FIGURE_END_OPEN
        });
        if sink.Close().is_ok() {
            g.set_brush(color);
            g.dc.DrawGeometry(&path, &g.solid, w, Some(&g.round_stroke));
        }
    }
}

pub fn draw_icon(g: &GpuEngine, glyph: IconGlyph, cx: f32, cy: f32, size: f32, color: Color) {
    let u = size / 24.0;
    let x0 = cx - size * 0.5;
    let y0 = cy - size * 0.5;
    let sw = (1.9 * u).max(1.25);

    match glyph {
        IconGlyph::Play => {
            fill_poly(
                g,
                &[
                    (x0 + 7.5 * u, y0 + 4.8 * u),
                    (x0 + 19.2 * u, y0 + 12.0 * u),
                    (x0 + 7.5 * u, y0 + 19.2 * u),
                ],
                color,
            );
        }
        IconGlyph::Pause => {
            g.fill_round_rect(x0 + 6.5 * u, y0 + 5.0 * u, 4.0 * u, 14.0 * u, 1.5 * u, color);
            g.fill_round_rect(x0 + 13.5 * u, y0 + 5.0 * u, 4.0 * u, 14.0 * u, 1.5 * u, color);
        }
        IconGlyph::Next => {
            fill_poly(
                g,
                &[
                    (x0 + 5.0 * u, y0 + 5.5 * u),
                    (x0 + 14.2 * u, y0 + 12.0 * u),
                    (x0 + 5.0 * u, y0 + 18.5 * u),
                ],
                color,
            );
            g.fill_round_rect(x0 + 15.8 * u, y0 + 5.5 * u, 3.0 * u, 13.0 * u, 1.3 * u, color);
        }
        IconGlyph::Prev => {
            fill_poly(
                g,
                &[
                    (x0 + 19.0 * u, y0 + 5.5 * u),
                    (x0 + 9.8 * u, y0 + 12.0 * u),
                    (x0 + 19.0 * u, y0 + 18.5 * u),
                ],
                color,
            );
            g.fill_round_rect(x0 + 5.2 * u, y0 + 5.5 * u, 3.0 * u, 13.0 * u, 1.3 * u, color);
        }
        IconGlyph::Note => {
            g.fill_circle(x0 + 7.5 * u, y0 + 17.5 * u, 3.0 * u, color);
            g.fill_circle(x0 + 16.5 * u, y0 + 15.5 * u, 3.0 * u, color);
            stroke_poly(
                g,
                &[
                    (x0 + 9.8 * u, y0 + 17.5 * u),
                    (x0 + 9.8 * u, y0 + 6.0 * u),
                    (x0 + 18.8 * u, y0 + 4.3 * u),
                    (x0 + 18.8 * u, y0 + 15.5 * u),
                ],
                false,
                sw,
                color,
            );
        }
        IconGlyph::Speaker => {
            fill_poly(
                g,
                &[
                    (x0 + 4.0 * u, y0 + 9.5 * u),
                    (x0 + 8.5 * u, y0 + 9.5 * u),
                    (x0 + 13.5 * u, y0 + 5.2 * u),
                    (x0 + 13.5 * u, y0 + 18.8 * u),
                    (x0 + 8.5 * u, y0 + 14.5 * u),
                    (x0 + 4.0 * u, y0 + 14.5 * u),
                ],
                color,
            );
            g.draw_arc(x0 + 13.5 * u, y0 + 12.0 * u, 4.2 * u, -48.0, 96.0, sw, color);
            g.draw_arc(x0 + 14.2 * u, y0 + 12.0 * u, 7.2 * u, -45.0, 90.0, sw, color);
        }
        IconGlyph::Muted => {
            fill_poly(
                g,
                &[
                    (x0 + 4.0 * u, y0 + 9.5 * u),
                    (x0 + 8.5 * u, y0 + 9.5 * u),
                    (x0 + 13.5 * u, y0 + 5.2 * u),
                    (x0 + 13.5 * u, y0 + 18.8 * u),
                    (x0 + 8.5 * u, y0 + 14.5 * u),
                    (x0 + 4.0 * u, y0 + 14.5 * u),
                ],
                color,
            );
            g.draw_line(
                x0 + 16.0 * u,
                y0 + 9.0 * u,
                x0 + 21.0 * u,
                y0 + 15.0 * u,
                sw,
                color,
            );
            g.draw_line(
                x0 + 21.0 * u,
                y0 + 9.0 * u,
                x0 + 16.0 * u,
                y0 + 15.0 * u,
                sw,
                color,
            );
        }
        IconGlyph::Mixer => {
            for &(px, ky) in &[(6.5f32, 9.5f32), (12.0, 15.0), (17.5, 8.0)] {
                g.draw_line(x0 + px * u, y0 + 4.5 * u, x0 + px * u, y0 + 19.5 * u, sw, color);
                g.fill_circle(x0 + px * u, y0 + ky * u, 2.3 * u, color);
            }
        }
        IconGlyph::Timer => {
            g.draw_line(x0 + 9.5 * u, y0 + 2.8 * u, x0 + 14.5 * u, y0 + 2.8 * u, sw, color);
            g.draw_arc(cx, cy + 1.5 * u, 7.6 * u, 0.0, 359.5, sw, color);
            g.draw_line(cx, cy + 1.5 * u, cx, cy - 3.0 * u, sw, color);
            g.draw_line(cx, cy + 1.5 * u, cx + 3.6 * u, cy + 3.0 * u, sw, color);
        }
        IconGlyph::Folder => {
            stroke_poly(
                g,
                &[
                    (x0 + 3.5 * u, y0 + 6.5 * u),
                    (x0 + 9.5 * u, y0 + 6.5 * u),
                    (x0 + 11.5 * u, y0 + 9.0 * u),
                    (x0 + 20.5 * u, y0 + 9.0 * u),
                    (x0 + 20.5 * u, y0 + 18.5 * u),
                    (x0 + 3.5 * u, y0 + 18.5 * u),
                ],
                true,
                sw,
                color,
            );
        }
        IconGlyph::Clipboard => {
            g.draw_round_rect(
                x0 + 5.5 * u,
                y0 + 5.5 * u,
                13.0 * u,
                15.0 * u,
                2.5 * u,
                sw,
                color,
            );
            g.fill_round_rect(x0 + 8.5 * u, y0 + 3.2 * u, 7.0 * u, 3.2 * u, 1.4 * u, color);
            g.draw_line(
                x0 + 8.5 * u,
                y0 + 11.5 * u,
                x0 + 15.5 * u,
                y0 + 11.5 * u,
                sw * 0.85,
                color,
            );
            g.draw_line(
                x0 + 8.5 * u,
                y0 + 15.5 * u,
                x0 + 13.5 * u,
                y0 + 15.5 * u,
                sw * 0.85,
                color,
            );
        }
        IconGlyph::System => {
            g.draw_round_rect(
                x0 + 4.5 * u,
                y0 + 4.5 * u,
                15.0 * u,
                15.0 * u,
                3.0 * u,
                sw,
                color,
            );
            stroke_poly(
                g,
                &[
                    (x0 + 6.5 * u, y0 + 13.5 * u),
                    (x0 + 9.8 * u, y0 + 13.5 * u),
                    (x0 + 11.5 * u, y0 + 8.5 * u),
                    (x0 + 13.6 * u, y0 + 16.0 * u),
                    (x0 + 15.5 * u, y0 + 11.5 * u),
                    (x0 + 17.5 * u, y0 + 11.5 * u),
                ],
                false,
                sw * 0.9,
                color,
            );
        }
        IconGlyph::Bell => {
            stroke_poly(
                g,
                &[
                    (x0 + 6.5 * u, y0 + 16.5 * u),
                    (x0 + 7.2 * u, y0 + 10.2 * u),
                    (x0 + 9.2 * u, y0 + 6.4 * u),
                    (x0 + 12.0 * u, y0 + 5.5 * u),
                    (x0 + 14.8 * u, y0 + 6.4 * u),
                    (x0 + 16.8 * u, y0 + 10.2 * u),
                    (x0 + 17.5 * u, y0 + 16.5 * u),
                ],
                false,
                sw,
                color,
            );
            g.draw_line(x0 + 4.8 * u, y0 + 16.5 * u, x0 + 19.2 * u, y0 + 16.5 * u, sw, color);
            g.fill_circle(cx, y0 + 19.2 * u, 1.5 * u, color);
        }
        IconGlyph::Settings => {
            g.draw_arc(cx, cy, 4.2 * u, 0.0, 359.5, sw, color);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                g.draw_line(
                    cx + 5.8 * u * a.cos(),
                    cy + 5.8 * u * a.sin(),
                    cx + 8.6 * u * a.cos(),
                    cy + 8.6 * u * a.sin(),
                    sw * 1.05,
                    color,
                );
            }
        }
        IconGlyph::Lock => {
            g.draw_round_rect(
                x0 + 5.5 * u,
                y0 + 10.5 * u,
                13.0 * u,
                9.5 * u,
                2.5 * u,
                sw,
                color,
            );
            g.draw_arc(cx, y0 + 10.0 * u, 4.0 * u, 180.0, 180.0, sw, color);
        }
        IconGlyph::Mic => {
            g.draw_round_rect(
                x0 + 9.2 * u,
                y0 + 3.8 * u,
                5.6 * u,
                10.2 * u,
                2.8 * u,
                sw,
                color,
            );
            g.draw_arc(cx, y0 + 11.2 * u, 6.2 * u, 0.0, 180.0, sw, color);
            g.draw_line(cx, y0 + 17.5 * u, cx, y0 + 20.5 * u, sw, color);
        }
        IconGlyph::Cam => {
            g.draw_round_rect(
                x0 + 3.5 * u,
                y0 + 7.0 * u,
                12.0 * u,
                10.0 * u,
                2.5 * u,
                sw,
                color,
            );
            fill_poly(
                g,
                &[
                    (x0 + 16.0 * u, y0 + 9.5 * u),
                    (x0 + 20.8 * u, y0 + 7.2 * u),
                    (x0 + 20.8 * u, y0 + 16.8 * u),
                    (x0 + 16.0 * u, y0 + 14.5 * u),
                ],
                color,
            );
        }
        IconGlyph::Bolt => {
            fill_poly(
                g,
                &[
                    (x0 + 13.5 * u, y0 + 3.2 * u),
                    (x0 + 6.5 * u, y0 + 13.2 * u),
                    (x0 + 11.5 * u, y0 + 13.2 * u),
                    (x0 + 10.5 * u, y0 + 20.8 * u),
                    (x0 + 17.5 * u, y0 + 10.8 * u),
                    (x0 + 12.5 * u, y0 + 10.8 * u),
                ],
                color,
            );
        }
        IconGlyph::Pin => {
            fill_poly(
                g,
                &[
                    (x0 + 9.0 * u, y0 + 4.5 * u),
                    (x0 + 15.0 * u, y0 + 4.5 * u),
                    (x0 + 16.5 * u, y0 + 12.0 * u),
                    (x0 + 7.5 * u, y0 + 12.0 * u),
                ],
                color,
            );
            g.draw_line(cx, y0 + 12.0 * u, cx, y0 + 20.0 * u, sw, color);
        }
        IconGlyph::Copy => {
            g.draw_round_rect(
                x0 + 8.5 * u,
                y0 + 7.5 * u,
                10.5 * u,
                12.0 * u,
                2.0 * u,
                sw * 0.9,
                color,
            );
            stroke_poly(
                g,
                &[
                    (x0 + 8.0 * u, y0 + 16.0 * u),
                    (x0 + 5.2 * u, y0 + 16.0 * u),
                    (x0 + 5.2 * u, y0 + 4.8 * u),
                    (x0 + 15.2 * u, y0 + 4.8 * u),
                    (x0 + 15.2 * u, y0 + 7.0 * u),
                ],
                false,
                sw * 0.9,
                color,
            );
        }
        IconGlyph::Close => {
            g.draw_line(x0 + 6.5 * u, y0 + 6.5 * u, x0 + 17.5 * u, y0 + 17.5 * u, sw, color);
            g.draw_line(x0 + 17.5 * u, y0 + 6.5 * u, x0 + 6.5 * u, y0 + 17.5 * u, sw, color);
        }
    }
}
