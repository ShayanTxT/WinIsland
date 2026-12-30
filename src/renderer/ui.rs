//! Immediate-mode GPU UI engine: spring animations, hit-testing, theme presets,
//! Concave MacBook Notch geometry, Liquid Metaball neck, and 8-tab command hub.

use super::d2d::{AlignX, FontKind, GpuEngine};
use super::icons::{IconGlyph, draw_icon};
use crate::config::tr;
use crate::math::{Color, Spring, fmt_mm_ss, fmt_net, has_rtl};
use crate::state::{AppModel, OsdKind, TabId, TimerMode};
use std::collections::HashMap;
use std::path::PathBuf;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

pub const CANVAS_W: f32 = 820.0;
pub const CANVAS_H: f32 = 380.0;
const EXP_BASE_W: f32 = 576.0;
const EXP_BASE_H: f32 = 296.0;

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SliderKind {
    MediaSeek,
    MasterVolume,
    AppVolume(u32),
    SettingScale,
    SettingTopMargin,
    SettingOffsetX,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ScrollZone {
    AudioDevices,
    MixerList,
    ShelfList,
    ClipList,
    NotifList,
}

#[derive(Debug, Clone)]
pub enum UiAction {
    Expand(Option<TabId>),
    Collapse,
    SelectTab(TabId),
    MediaToggle,
    MediaPrev,
    MediaNext,
    MediaSession(String),
    FocusMediaApp,
    ToggleMute,
    ToggleAppMute(u32),
    SelectAudioDevice(String),
    TimerToggle,
    TimerReset,
    TimerPreset(i32),
    TimerAdjust(i32),
    TimerMode(TimerMode),
    FocusScratchpad,
    CopyCalc,
    ShelfAddBrowse,
    ShelfDragAll,
    ShelfDragOne(PathBuf),
    ShelfZip,
    ShelfCopyPaths,
    ShelfClear,
    ShelfRemove(PathBuf),
    ClipCopy(u64),
    ClipPin(u64),
    ClipRemove(u64),
    ClipClear,
    NotifDismiss(u32),
    OpenNotifSettings,
    SetStyle(&'static str),
    SetTheme(&'static str),
    ToggleLang,
    CycleMonitor,
    ToggleSetting(&'static str),
}

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: UiAction,
    pub pointer: bool,
}

#[derive(Debug, Clone)]
pub struct SliderRegion {
    pub id: SliderKind,
    pub rect: Rect,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct ScrollRegion {
    pub zone: ScrollZone,
    pub rect: Rect,
    pub max_scroll: f32,
}

pub struct UiState {
    pub pill_w: Spring,
    pub pill_h: Spring,
    pub pill_r: Spring,
    pub pill_y: Spring,
    pub split_w: Spring,
    pub exp_fade: Spring,
    pub tab_ind_x: Spring,
    pub tab_ind_w: Spring,
    pub tab_ind_snap: bool,
    pub bar_heights: [f32; 9],
    pub accent: Color,

    pub main_rect: Rect,
    pub split_rect: Option<Rect>,

    pub cursor_x: f32,
    pub cursor_y: f32,
    pub hovered_capsule: bool,
    pub hover_enter_time: Option<std::time::Instant>,
    pub drag_over_files: bool,

    pub active_slider: Option<SliderKind>,
    pub active_drag_file: Option<(UiAction, f32, f32, bool)>,
    pub slider_preview: HashMap<SliderKind, f32>,
    pub scrolls: HashMap<ScrollZone, f32>,

    pub hits: Vec<HitRegion>,
    pub sliders: Vec<SliderRegion>,
    pub scroll_zones: Vec<ScrollRegion>,
    pub note_rect: Option<Rect>,

    pub compact_scroll_x: f32,
    pub compact_pause_t: f32,
    pub compact_last_title: String,
    pub media_scroll_x: f32,
    pub media_pause_t: f32,
    pub media_last_title: String,
    pub anim_time: f32,
}

impl UiState {
    pub fn new() -> Self {
        Self {
            pill_w: Spring::new(172.0, 320.0, 0.72),
            pill_h: Spring::new(32.0, 320.0, 0.74),
            pill_r: Spring::new(16.0, 320.0, 0.76),
            pill_y: Spring::new(10.0, 360.0, 0.80),
            split_w: Spring::new(0.0, 300.0, 0.72),
            exp_fade: Spring::new(0.0, 340.0, 0.82),
            tab_ind_x: Spring::new(0.0, 380.0, 0.78),
            tab_ind_w: Spring::new(66.0, 380.0, 0.78),
            tab_ind_snap: true,
            bar_heights: [0.14; 9],
            accent: Color::hex(0x7C5CFF, 1.0),
            main_rect: Rect::new(324.0, 10.0, 172.0, 32.0),
            split_rect: None,
            cursor_x: -999.0,
            cursor_y: -999.0,
            hovered_capsule: false,
            hover_enter_time: None,
            drag_over_files: false,
            active_slider: None,
            active_drag_file: None,
            slider_preview: HashMap::new(),
            scrolls: HashMap::new(),
            hits: Vec::with_capacity(64),
            sliders: Vec::with_capacity(16),
            scroll_zones: Vec::with_capacity(8),
            note_rect: None,
            compact_scroll_x: 0.0,
            compact_pause_t: 1.4,
            compact_last_title: String::new(),
            media_scroll_x: 0.0,
            media_pause_t: 1.4,
            media_last_title: String::new(),
            anim_time: 0.0,
        }
    }

    pub fn snap_immediate(&mut self, model: &AppModel) {
        let (tw, th, tr, ty, tsplit) = self.compute_targets(model);
        self.pill_w.set_immediate(tw);
        self.pill_h.set_immediate(th);
        self.pill_r.set_immediate(tr);
        self.pill_y.set_immediate(ty);
        self.split_w.set_immediate(tsplit);
        self.exp_fade
            .set_immediate(if model.expanded { 1.0 } else { 0.0 });
        self.tab_ind_snap = true;
        self.accent = model.media.accent;
    }

    fn compute_targets(&self, m: &AppModel) -> (f32, f32, f32, f32, f32) {
        let sc = m.settings.ui_scale;
        let is_notch = m.settings.style_mode == "notch";
        let base_y = if is_notch {
            0.0
        } else {
            m.settings.top_margin as f32
        };

        let tw;
        let th;
        if m.expanded {
            tw = EXP_BASE_W * sc;
            th = EXP_BASE_H * sc;
        } else {
            match m.osd.kind {
                OsdKind::Volume => {
                    tw = 260.0 * sc;
                    th = 40.0 * sc;
                }
                OsdKind::Lock | OsdKind::Power => {
                    tw = 216.0 * sc;
                    th = 36.0 * sc;
                }
                OsdKind::Privacy => {
                    tw = 256.0 * sc;
                    th = 38.0 * sc;
                }
                OsdKind::TimerDone => {
                    tw = 270.0 * sc;
                    th = 44.0 * sc;
                }
                OsdKind::Notif => {
                    tw = 392.0 * sc;
                    th = 58.0 * sc;
                }
                OsdKind::None => {
                    let peek: f32 = if self.hovered_capsule && m.settings.hover_peek {
                        12.0
                    } else {
                        0.0
                    };
                    let h_boost: f32 = if self.hovered_capsule && m.settings.hover_peek {
                        2.0
                    } else {
                        0.0
                    };
                    if m.media.active {
                        let ctrl_boost: f32 = if self.hovered_capsule && m.settings.hover_controls {
                            50.0
                        } else {
                            0.0
                        };
                        tw = 244.0 * sc + peek.max(ctrl_boost);
                        th = 34.0 * sc + h_boost;
                    } else if m.timer.active {
                        tw = 156.0 * sc + peek;
                        th = 34.0 * sc + h_boost;
                    } else {
                        tw = 172.0 * sc + peek;
                        th = 32.0 * sc + h_boost;
                    }
                }
            }
        }

        let tr = if m.expanded {
            if is_notch { 24.0 * sc } else { 28.0 * sc }
        } else if m.osd.kind == OsdKind::Notif {
            24.0 * sc
        } else {
            th * 0.5
        };

        let ty = if m.fullscreen_hidden {
            -(th + 30.0)
        } else {
            base_y
        };
        let tsplit = if !m.expanded
            && m.osd.kind == OsdKind::None
            && m.media.active
            && m.timer.active
        {
            78.0 * sc
        } else {
            0.0
        };
        (tw, th, tr, ty, tsplit)
    }

    pub fn step(&mut self, m: &AppModel, dt: f32) -> bool {
        let dt = dt.clamp(0.001, 0.05);
        self.anim_time += dt;

        let (tw, th, tr, ty, tsplit) = self.compute_targets(m);
        self.pill_w.target = tw;
        self.pill_h.target = th;
        self.pill_r.target = tr;
        self.pill_y.target = ty;
        self.split_w.target = tsplit;
        self.exp_fade.target = if m.expanded { 1.0 } else { 0.0 };

        let mut moving = false;
        moving |= self.pill_w.step(dt);
        moving |= self.pill_h.step(dt);
        moving |= self.pill_r.step(dt);
        moving |= self.pill_y.step(dt);
        moving |= self.split_w.step(dt);
        moving |= self.exp_fade.step(dt);
        moving |= self.tab_ind_x.step(dt);
        moving |= self.tab_ind_w.step(dt);

        // Smooth accent color transition
        let target_acc = if m.osd.kind == OsdKind::TimerDone {
            Color::hex(0xFF9F0A, 1.0)
        } else if m.media.active {
            m.media.accent
        } else {
            Color::hex(0x7C5CFF, 1.0)
        };
        self.accent = self.accent.lerp(target_acc, (dt * 7.5).clamp(0.0, 1.0));

        // Smooth spectrum bars
        for i in 0..9 {
            let rate = (dt * 18.0).clamp(0.0, 1.0);
            self.bar_heights[i] += (m.spectrum[i] - self.bar_heights[i]) * rate;
        }

        // Update marquee clocks
        let title = if m.media.title.is_empty() {
            &m.media.app
        } else {
            &m.media.title
        };
        if *title != self.compact_last_title {
            self.compact_last_title = title.clone();
            self.compact_scroll_x = 0.0;
            self.compact_pause_t = 1.4;
        }
        if m.expanded
            && *title != self.media_last_title
        {
            self.media_last_title = title.clone();
            self.media_scroll_x = 0.0;
            self.media_pause_t = 1.4;
        }

        // Active animations keep VSync cadence running
        moving
            || m.media.is_playing()
            || m.timer.running
            || m.osd.kind != OsdKind::None
            || m.privacy.mic_active()
            || m.privacy.cam_active()
            || self.hovered_capsule
    }

    pub fn hit_test_capsule(&self, px: f32, py: f32) -> bool {
        if in_rounded_rect(px, py, self.main_rect, self.pill_r.value) {
            return true;
        }
        if let Some(sr) = self.split_rect
            && in_rounded_rect(px, py, sr, sr.h * 0.5)
        {
            return true;
        }
        false
    }

    pub fn scroll(&mut self, px: f32, py: f32, delta_y: f32) -> bool {
        for z in self.scroll_zones.iter().rev() {
            if z.rect.contains(px, py) && z.max_scroll > 0.5 {
                let cur = self.scrolls.get(&z.zone).copied().unwrap_or(0.0);
                let next = (cur - delta_y * 0.45).clamp(0.0, z.max_scroll);
                self.scrolls.insert(z.zone.clone(), next);
                return true;
            }
        }
        false
    }

    pub fn render(&mut self, g: &mut GpuEngine, m: &AppModel) {
        self.hits.clear();
        self.sliders.clear();
        self.scroll_zones.clear();
        self.note_rect = None;

        let sc = m.settings.ui_scale;
        let is_notch = m.settings.style_mode == "notch";
        let pw = self.pill_w.value;
        let ph = self.pill_h.value;
        let pr = self.pill_r.value;
        let py = self.pill_y.value;
        let sw = self.split_w.value;

        let max_split = 78.0 * sc;
        let split_ratio = if max_split > 1.0 {
            (sw / max_split).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let split_gap = if sw > 2.0 {
            -10.0 + 19.0 * split_ratio
        } else {
            0.0
        };
        let total_w = pw
            + if sw > 2.0 {
                (split_gap + sw).max(0.0)
            } else {
                0.0
            };
        let px = (CANVAS_W - total_w) * 0.5;
        let sx = px + pw + split_gap;

        self.main_rect = Rect::new(px, py, pw, ph);
        self.split_rect = if sw > 8.0 && !m.expanded && !m.fullscreen_hidden {
            Some(Rect::new(sx, py, sw, ph))
        } else {
            None
        };

        let fs_alpha = if m.fullscreen_hidden { 0.0 } else { 1.0 };
        if fs_alpha <= 0.01 && self.pill_y.value < -ph {
            return;
        }

        // Theme base & tint colors
        let theme = m.settings.theme_preset.as_str();
        let (base_rgb, base_alpha, rim_alpha) = match theme {
            "glass" => (Color::hex(0x131520, 1.0), 0.86, 0.28),
            "obsidian" => (Color::hex(0x050508, 1.0), 0.98, 0.16),
            _ => (Color::hex(0x090A10, 1.0), 0.95, 0.22),
        };
        let tint_strength = if theme == "obsidian" || !m.settings.ambient_glow {
            0.0
        } else if m.expanded {
            0.14
        } else if m.media.active {
            0.08
        } else {
            0.0
        };
        let surface_c0 = base_rgb.tint(self.accent, tint_strength).with_alpha(base_alpha);
        let surface_c1 = base_rgb.with_alpha(base_alpha);

        // 1. Soft Ambient Rim Glow (kept smoothly within per-pixel alpha canvas)
        if m.settings.ambient_glow
            && !m.fullscreen_hidden
            && (m.media.active || m.expanded || m.osd.kind != OsdKind::None)
            && theme != "obsidian"
        {
            let glow_op = if m.expanded {
                0.32
            } else if m.media.is_playing() {
                0.28
            } else {
                0.15
            };
            g.fill_radial_glow(
                px + pw * 0.5,
                py + ph * 0.5,
                pw * 0.54 + 20.0,
                ph * 0.54 + 12.0,
                self.accent.with_alpha(0.55 * glow_op),
                self.accent.with_alpha(0.18 * glow_op),
                self.accent.with_alpha(0.0),
            );
        }

        // 2. Liquid Metaball bridge connecting main pill & split timer bubble
        if sw > 4.0 && !m.expanded && !m.fullscreen_hidden {
            let pinch = ((split_ratio - 0.16) / 0.62).max(0.0);
            if pinch < 0.96 && split_gap > -8.0 && split_gap <= 14.0 {
                g.draw_metaball_neck(px, pw, sx, py, ph, pinch, surface_c1);
            }
        }

        // 3. Split Live Activity Bubble (Timer alongside Media)
        if let Some(sr) = self.split_rect {
            let sr_rad = if is_notch {
                (16.0 * sc).min(sr.h * 0.5)
            } else {
                sr.h * 0.5
            };
            // Drop shadow
            if !is_notch {
                g.fill_round_rect(
                    sr.x,
                    sr.y + 3.0,
                    sr.w,
                    sr.h + 2.0,
                    sr_rad,
                    Color::rgba(0, 0, 0, 0.42),
                );
            }
            g.fill_round_rect(sr.x, sr.y, sr.w, sr.h, sr_rad, surface_c1);
            g.draw_round_rect(
                sr.x,
                sr.y,
                sr.w,
                sr.h,
                sr_rad,
                1.0,
                Color::rgba(255, 255, 255, 0.16),
            );

            let ring_cx = sr.x + 17.0 * sc;
            let ring_cy = sr.y + sr.h * 0.5;
            let arc_r = 6.5 * sc;
            g.draw_arc(
                ring_cx,
                ring_cy,
                arc_r,
                0.0,
                359.5,
                2.0 * sc,
                Color::rgba(255, 255, 255, 0.18),
            );
            let prog_col = if m.timer.running {
                Color::hex(0xFF9F0A, 1.0)
            } else {
                Color::hex(0xA6A8BA, 1.0)
            };
            g.draw_arc(
                ring_cx,
                ring_cy,
                arc_r,
                -90.0,
                m.timer.progress() * 360.0,
                2.0 * sc,
                prog_col,
            );
            if sr.w >= 58.0 * sc {
                g.draw_text(
                    &m.timer.formatted(),
                    sr.x + 26.0 * sc,
                    sr.y,
                    sr.w - 34.0 * sc,
                    sr.h,
                    FontKind::Mono,
                    2,
                    10.8 * sc,
                    AlignX::Right,
                    false,
                    prog_col,
                );
            }
            self.hits.push(HitRegion {
                rect: sr,
                action: UiAction::Expand(Some(TabId::Focus)),
                pointer: true,
            });
        }

        // 4. Main Capsule Shadow + Surface (with MacBook Concave Notch Ears when style == "notch")
        if !is_notch {
            g.fill_round_rect(
                px - 1.0,
                py + 3.0,
                pw + 2.0,
                ph + 2.0,
                pr,
                Color::rgba(0, 0, 0, 0.38),
            );
        }

        let ear = if is_notch {
            if m.expanded { 14.0 * sc } else { 10.0 * sc }
        } else {
            0.0
        };
        let notch_geom = if is_notch {
            g.build_notch_geometry(px, py, pw, ph, pr, ear)
        } else {
            None
        };

        if let Some(ref geom) = notch_geom {
            unsafe {
                g.set_brush(surface_c0);
                g.dc.FillGeometry(geom, &g.solid, None);
                let border_col = if self.hovered_capsule || self.drag_over_files || m.expanded {
                    Color::rgba(255, 255, 255, rim_alpha + 0.08)
                } else {
                    Color::rgba(255, 255, 255, 0.14)
                };
                g.set_brush(border_col);
                g.dc.DrawGeometry(geom, &g.solid, 1.0, None);
            }
        } else {
            g.fill_linear_round_rect(px, py, pw, ph, pr, surface_c0, surface_c1, false);
            let border_col = if self.drag_over_files {
                Color::hex(0x38BDF8, 0.78)
            } else if self.hovered_capsule || m.expanded {
                Color::rgba(255, 255, 255, rim_alpha)
            } else {
                Color::rgba(255, 255, 255, 0.14)
            };
            g.draw_round_rect(px, py, pw, ph, pr, 1.05, border_col);

            // Top specular glass highlight edge
            let spec_w = (pw - pr * 2.0).max(12.0);
            let spec_x = px + (pw - spec_w) * 0.5;
            g.draw_line(
                spec_x,
                py + 1.0,
                spec_x + spec_w,
                py + 1.0,
                1.0,
                Color::rgba(
                    255,
                    255,
                    255,
                    if self.hovered_capsule { 0.24 } else { 0.12 },
                ),
            );
        }

        // 5. Clip interior content seamlessly inside exact Pill or Concave Notch silhouette
        let clip_layer = if let Some(ref geom) = notch_geom {
            let g_mask: windows::Win32::Graphics::Direct2D::ID2D1Geometry = geom.clone().into();
            g.push_clip_geometry(
                &g_mask,
                D2D_RECT_F {
                    left: px - ear - 2.0,
                    top: py,
                    right: px + pw + ear + 2.0,
                    bottom: py + ph + 2.0,
                },
            )
        } else {
            g.push_clip_round(
                px + 0.5,
                py + 0.5,
                (pw - 1.0).max(2.0),
                (ph - 1.0).max(2.0),
                (pr - 0.5).max(1.0),
            )
        };

        // 6. Content layers: Compact / OSD vs Expanded Hub
        let show_expanded = m.expanded && pw > EXP_BASE_W * sc * 0.56;
        if show_expanded {
            self.render_expanded(g, m, px, py, pw, ph, sc);
        } else if !m.expanded && pw < EXP_BASE_W * sc * 0.68 {
            self.render_compact(g, m, px, py, pw, ph, sc);
        }

        if let Some(layer) = clip_layer {
            g.pop_clip_round(layer);
        }
    }

    fn render_compact(
        &mut self,
        g: &mut GpuEngine,
        m: &AppModel,
        px: f32,
        py: f32,
        pw: f32,
        ph: f32,
        sc: f32,
    ) {
        // Default background click expands relevant tab
        let click_tab = match m.osd.kind {
            OsdKind::Notif => Some(TabId::Alerts),
            OsdKind::TimerDone => Some(TabId::Focus),
            OsdKind::None if m.media.active => Some(TabId::Media),
            OsdKind::None if m.timer.active => Some(TabId::Focus),
            _ => None,
        };

        // OSD overlays first!
        match m.osd.kind {
            OsdKind::Volume => {
                let muted = m.osd.flag;
                draw_icon(
                    g,
                    if muted {
                        IconGlyph::Muted
                    } else {
                        IconGlyph::Speaker
                    },
                    px + 22.0 * sc,
                    py + ph * 0.5,
                    17.0 * sc,
                    if muted {
                        Color::hex(0xFF453A, 1.0)
                    } else {
                        Color::rgba(255, 255, 255, 0.96)
                    },
                );
                let pct_txt = if muted {
                    tr(&m.settings.language, "muted").to_string()
                } else {
                    format!("{}%", (m.osd.value * 100.0).round() as i32)
                };
                let bar_x = px + 40.0 * sc;
                let bar_w = (pw - 96.0 * sc).max(40.0);
                let bar_y = py + (ph - 6.0 * sc) * 0.5;
                g.fill_round_rect(
                    bar_x,
                    bar_y,
                    bar_w,
                    6.0 * sc,
                    3.0 * sc,
                    Color::rgba(255, 255, 255, 0.16),
                );
                let fill_w = if muted {
                    0.0
                } else {
                    bar_w * m.osd.value.clamp(0.0, 1.0)
                };
                g.fill_round_rect(
                    bar_x,
                    bar_y,
                    fill_w,
                    6.0 * sc,
                    3.0 * sc,
                    self.accent,
                );
                g.draw_text(
                    &pct_txt,
                    px + pw - 52.0 * sc,
                    py,
                    40.0 * sc,
                    ph,
                    FontKind::Mono,
                    2,
                    11.5 * sc,
                    AlignX::Right,
                    false,
                    if muted {
                        Color::hex(0xFF453A, 1.0)
                    } else {
                        Color::rgba(245, 245, 252, 0.95)
                    },
                );
            }
            OsdKind::Lock => {
                let col = if m.osd.flag {
                    Color::hex(0x30D158, 1.0)
                } else {
                    Color::hex(0x9A9CAE, 1.0)
                };
                draw_icon(g, IconGlyph::Lock, px + 26.0 * sc, py + ph * 0.5, 16.0 * sc, col);
                g.draw_text(
                    &m.osd.title,
                    px + 42.0 * sc,
                    py,
                    pw - 54.0 * sc,
                    ph,
                    FontKind::Ui,
                    2,
                    12.0 * sc,
                    AlignX::Left,
                    false,
                    if m.osd.flag {
                        Color::rgba(246, 246, 252, 1.0)
                    } else {
                        Color::hex(0xA4A6B8, 1.0)
                    },
                );
            }
            OsdKind::Power => {
                let col = if m.osd.flag {
                    Color::hex(0x30D158, 1.0)
                } else {
                    Color::hex(0xFF9F0A, 1.0)
                };
                draw_icon(g, IconGlyph::Bolt, px + 24.0 * sc, py + ph * 0.5, 16.0 * sc, col);
                g.draw_text(
                    &m.osd.title,
                    px + 40.0 * sc,
                    py,
                    pw - 52.0 * sc,
                    ph,
                    FontKind::Ui,
                    2,
                    11.5 * sc,
                    AlignX::Left,
                    has_rtl(&m.osd.title),
                    Color::rgba(246, 246, 252, 1.0),
                );
            }
            OsdKind::Privacy => {
                let is_cam = m.osd.app == "cam";
                let col = if is_cam {
                    Color::hex(0x30D158, 1.0)
                } else {
                    Color::hex(0xFF9500, 1.0)
                };
                draw_icon(
                    g,
                    if is_cam {
                        IconGlyph::Cam
                    } else {
                        IconGlyph::Mic
                    },
                    px + 24.0 * sc,
                    py + ph * 0.5,
                    16.0 * sc,
                    col,
                );
                g.draw_text(
                    &m.osd.title,
                    px + 38.0 * sc,
                    py,
                    pw - 50.0 * sc,
                    ph,
                    FontKind::Ui,
                    2,
                    11.5 * sc,
                    AlignX::Left,
                    has_rtl(&m.osd.title),
                    col,
                );
            }
            OsdKind::TimerDone => {
                let col = Color::hex(0xFF9F0A, 1.0);
                draw_icon(g, IconGlyph::Timer, px + 28.0 * sc, py + ph * 0.5, 18.0 * sc, col);
                g.draw_text(
                    &m.osd.title,
                    px + 46.0 * sc,
                    py,
                    pw - 60.0 * sc,
                    ph,
                    FontKind::Ui,
                    2,
                    12.5 * sc,
                    AlignX::Left,
                    has_rtl(&m.osd.title),
                    col,
                );
            }
            OsdKind::Notif => {
                let bx = px + 14.0 * sc;
                let by = py + (ph - 30.0 * sc) * 0.5;
                g.fill_round_rect(
                    bx,
                    by,
                    30.0 * sc,
                    30.0 * sc,
                    15.0 * sc,
                    Color::hex(0x7C5CFF, 0.28),
                );
                draw_icon(
                    g,
                    IconGlyph::Bell,
                    bx + 15.0 * sc,
                    by + 15.0 * sc,
                    15.0 * sc,
                    Color::hex(0xD6CAFF, 1.0),
                );
                let head = if !m.osd.title.is_empty() && m.osd.title != m.osd.app {
                    format!("{} • {}", m.osd.app, m.osd.title)
                } else if !m.osd.title.is_empty() {
                    m.osd.title.clone()
                } else {
                    m.osd.app.clone()
                };
                let rtl = has_rtl(&head) || has_rtl(&m.osd.body);
                let tx = px + 54.0 * sc;
                let tw = pw - 68.0 * sc;
                if m.osd.body.is_empty() {
                    g.draw_text(
                        &head,
                        tx,
                        py,
                        tw,
                        ph,
                        FontKind::Ui,
                        2,
                        12.0 * sc,
                        if rtl { AlignX::Right } else { AlignX::Left },
                        rtl,
                        Color::rgba(246, 246, 252, 1.0),
                    );
                } else {
                    g.draw_text(
                        &head,
                        tx,
                        py + 8.0 * sc,
                        tw,
                        20.0 * sc,
                        FontKind::Ui,
                        2,
                        11.8 * sc,
                        if rtl { AlignX::Right } else { AlignX::Left },
                        rtl,
                        Color::rgba(246, 246, 252, 1.0),
                    );
                    g.draw_text(
                        &m.osd.body,
                        tx,
                        py + 28.0 * sc,
                        tw,
                        18.0 * sc,
                        FontKind::Ui,
                        0,
                        10.8 * sc,
                        if rtl { AlignX::Right } else { AlignX::Left },
                        rtl,
                        Color::hex(0xA4A6B8, 1.0),
                    );
                }
            }
            OsdKind::None if m.media.active => {
                // Mini album art box
                let art_sz = (ph - 10.0 * sc).min(23.0 * sc);
                let ax = px + 10.0 * sc;
                let ay = py + (ph - art_sz) * 0.5;
                if let Some(ref bmp) = g.art_bmp {
                    g.draw_bitmap_round(bmp, ax, ay, art_sz, art_sz, 6.0 * sc, 1.0);
                } else {
                    g.fill_linear_round_rect(
                        ax,
                        ay,
                        art_sz,
                        art_sz,
                        6.0 * sc,
                        self.accent,
                        Color::hex(0x181824, 1.0),
                        true,
                    );
                    draw_icon(
                        g,
                        IconGlyph::Note,
                        ax + art_sz * 0.5,
                        ay + art_sz * 0.5,
                        12.0 * sc,
                        Color::rgba(255, 255, 255, 0.95),
                    );
                }

                // Right cluster: Hover Mini-Transport OR Live Spectrum + Privacy dots
                let show_hover = self.hovered_capsule && m.settings.hover_controls;
                let right_w = if show_hover {
                    76.0 * sc
                } else {
                    let mut w = 28.0 * sc;
                    if m.privacy.mic_active() {
                        w += 10.0 * sc;
                    }
                    if m.privacy.cam_active() {
                        w += 10.0 * sc;
                    }
                    w
                };

                if show_hover {
                    let btn_sz = 22.0 * sc;
                    let cy = py + ph * 0.5;
                    let gx = px + pw - 10.0 * sc - 3.0 * btn_sz - 4.0 * sc;
                    for (i, (glyph, action)) in [
                        (IconGlyph::Prev, UiAction::MediaPrev),
                        (
                            if m.media.is_playing() {
                                IconGlyph::Pause
                            } else {
                                IconGlyph::Play
                            },
                            UiAction::MediaToggle,
                        ),
                        (IconGlyph::Next, UiAction::MediaNext),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let bx = gx + (i as f32) * (btn_sz + 2.0 * sc);
                        let by = cy - btn_sz * 0.5;
                        let r = Rect::new(bx, by, btn_sz, btn_sz);
                        if r.contains(self.cursor_x, self.cursor_y) {
                            g.fill_round_rect(
                                bx,
                                by,
                                btn_sz,
                                btn_sz,
                                btn_sz * 0.5,
                                Color::rgba(255, 255, 255, 0.20),
                            );
                        }
                        draw_icon(
                            g,
                            glyph,
                            bx + btn_sz * 0.5,
                            cy,
                            12.0 * sc,
                            Color::rgba(246, 246, 252, 1.0),
                        );
                        self.hits.push(HitRegion {
                            rect: r,
                            action,
                            pointer: true,
                        });
                    }
                } else {
                    // 5-bar real-time spectrum
                    let rx = px + pw - 12.0 * sc;
                    let cy = py + ph * 0.5;
                    for i in 0..5 {
                        let lvl = self.bar_heights[(i * 2).min(8)];
                        let bh = (lvl * 15.0 * sc).clamp(4.0 * sc, 16.0 * sc);
                        let bx = rx - ((4 - i) as f32) * 5.0 * sc - 2.6 * sc;
                        g.fill_round_rect(
                            bx,
                            cy - bh * 0.5,
                            2.6 * sc,
                            bh,
                            1.3 * sc,
                            self.accent.with_alpha(if m.media.is_playing() { 0.96 } else { 0.45 }),
                        );
                    }
                    // Privacy indicator dots
                    let mut dot_x = rx - 28.0 * sc;
                    if m.privacy.cam_active() {
                        g.fill_circle(dot_x, cy, 3.0 * sc, Color::hex(0x30D158, 1.0));
                        dot_x -= 9.0 * sc;
                    }
                    if m.privacy.mic_active() {
                        g.fill_circle(dot_x, cy, 3.0 * sc, Color::hex(0xFF9500, 1.0));
                    }
                }

                // Title marquee area
                let title = if m.media.title.is_empty() {
                    &m.media.app
                } else {
                    &m.media.title
                };
                let tx = ax + art_sz + 8.0 * sc;
                let tw = (px + pw - right_w - 14.0 * sc - tx).max(20.0);
                self.draw_marquee_text(
                    g,
                    title,
                    tx,
                    py,
                    tw,
                    ph,
                    11.2 * sc,
                    1,
                    Color::rgba(244, 244, 252, if m.media.is_playing() { 0.98 } else { 0.68 }),
                    m.media.is_playing() && !self.hovered_capsule,
                    true,
                );
            }
            OsdKind::None if m.timer.active => {
                let cx = px + 20.0 * sc;
                let cy = py + ph * 0.5;
                g.draw_arc(
                    cx,
                    cy,
                    7.2 * sc,
                    0.0,
                    359.5,
                    2.1 * sc,
                    Color::rgba(255, 255, 255, 0.22),
                );
                let tcol = if m.timer.running {
                    Color::hex(0xFF9F0A, 1.0)
                } else {
                    Color::hex(0xA6A8BA, 1.0)
                };
                g.draw_arc(
                    cx,
                    cy,
                    7.2 * sc,
                    -90.0,
                    m.timer.progress() * 360.0,
                    2.1 * sc,
                    tcol,
                );
                g.draw_text(
                    &m.timer.formatted(),
                    px + 34.0 * sc,
                    py,
                    pw - 46.0 * sc,
                    ph,
                    FontKind::Mono,
                    2,
                    12.0 * sc,
                    AlignX::Right,
                    false,
                    tcol,
                );
            }
            OsdKind::None => {
                // Idle pill: pulsing indicator dot, optional shelf count badge, clock
                let pulse = 0.55 + 0.45 * (self.anim_time * 2.2).sin();
                let dot_col = if m.privacy.cam_active() {
                    Color::hex(0x30D158, 1.0)
                } else if m.privacy.mic_active() {
                    Color::hex(0xFF9500, 1.0)
                } else if !m.shelf.is_empty() {
                    Color::hex(0x38BDF8, 1.0)
                } else {
                    Color::hex(0x30D158, pulse)
                };
                g.fill_circle(px + 17.0 * sc, py + ph * 0.5, 3.6 * sc, dot_col);

                if !m.shelf.is_empty() {
                    let badge = format!("{}F", m.shelf.len());
                    g.draw_text(
                        &badge,
                        px + 25.0 * sc,
                        py,
                        36.0 * sc,
                        ph,
                        FontKind::Mono,
                        2,
                        10.5 * sc,
                        AlignX::Left,
                        false,
                        Color::hex(0x38BDF8, 1.0),
                    );
                } else if m.timer.active {
                    // unreachable here but clear
                }

                if m.settings.show_idle_clock {
                    let clk = crate::config::local_clock_hh_mm();
                    g.draw_text(
                        &clk,
                        px + 54.0 * sc,
                        py,
                        pw - 68.0 * sc,
                        ph,
                        FontKind::Mono,
                        1,
                        12.0 * sc,
                        AlignX::Right,
                        false,
                        Color::rgba(242, 242, 250, 0.95),
                    );
                }
            }
        }

        // Fallback click hit region for compact pill body (after child hover controls so child hits win!)
        // Wait: hit resolution iterates in REVERSE order (top-most pushed wins), so push background FIRST?
        // Actually if we iterate forward or push background with lowest priority, let's check our hit_click convention!
        // Convention in UIState: we iterate `hits.iter().rev()`? No! Look: hover controls pushed BEFORE background?
        // If we push background AT INDEX 0 or insert(0), then `hits.iter().rev()` hits child buttons FIRST!
        self.hits.insert(
            0,
            HitRegion {
                rect: Rect::new(px, py, pw, ph),
                action: UiAction::Expand(click_tab),
                pointer: true,
            },
        );
    }

    fn render_expanded(
        &mut self,
        g: &mut GpuEngine,
        m: &AppModel,
        px: f32,
        py: f32,
        pw: f32,
        ph: f32,
        sc: f32,
    ) {
        let lang = m.settings.language.as_str();

        // Atmospheric blurred album art backdrop (clipped seamlessly inside active capsule!)
        if m.settings.ambient_glow
            && m.settings.theme_preset != "obsidian"
            && let Some(ref blurred) = g.art_blurred_bmp
            && m.media.active
        {
            let art_op = if m.active_tab == TabId::Media { 0.44 } else { 0.24 };
            let ear = if m.settings.style_mode == "notch" { 16.0 * sc } else { 0.0 };
            g.draw_bitmap_fill_rect(blurred, px - ear, py, pw + ear * 2.0, ph, art_op);
            // Rich vertical vignette so text stays razor-crisp & fills top-edge flush in Notch mode
            g.fill_linear_round_rect(
                px - ear,
                py,
                pw + ear * 2.0,
                ph,
                0.0,
                Color::rgba(8, 9, 14, 0.34),
                Color::rgba(8, 9, 14, 0.88),
                true,
            );
        }

        let pad_x = 16.0 * sc;
        let pad_y = 12.0 * sc;
        let ix = px + pad_x;
        let iy = py + pad_y;
        let iw = pw - pad_x * 2.0;

        // Top Bar: Date/Time Pill + Optional Privacy Pill + 8-Tab Sliding Segmented Bar + Close button
        let date_txt = crate::config::formatted_today(lang);
        let date_rtl = has_rtl(&date_txt);
        g.draw_text(
            &date_txt,
            ix,
            iy,
            118.0 * sc,
            26.0 * sc,
            FontKind::Ui,
            1,
            11.0 * sc,
            AlignX::Left,
            date_rtl,
            Color::hex(0xC2C4D6, 1.0),
        );

        let left_used = 122.0 * sc;
        if m.privacy.mic_active() || m.privacy.cam_active() {
            let p_col = if m.privacy.cam_active() {
                Color::hex(0x30D158, 1.0)
            } else {
                Color::hex(0xFF9500, 1.0)
            };
            let lbl = if m.privacy.cam_active() { "CAM" } else { "MIC" };
            let pw_pill = 44.0 * sc;
            g.fill_round_rect(
                ix + left_used,
                iy + 4.0 * sc,
                pw_pill,
                18.0 * sc,
                9.0 * sc,
                p_col.with_alpha(0.18),
            );
            g.fill_circle(ix + left_used + 10.0 * sc, iy + 13.0 * sc, 2.8 * sc, p_col);
            g.draw_text(
                lbl,
                ix + left_used + 14.0 * sc,
                iy + 4.0 * sc,
                26.0 * sc,
                18.0 * sc,
                FontKind::Mono,
                2,
                9.5 * sc,
                AlignX::Center,
                false,
                p_col,
            );
        }

        // Close Circle
        let close_sz = 26.0 * sc;
        let close_r = Rect::new(ix + iw - close_sz, iy + 1.0 * sc, close_sz, close_sz);
        if close_r.contains(self.cursor_x, self.cursor_y) {
            g.fill_round_rect(
                close_r.x,
                close_r.y,
                close_r.w,
                close_r.h,
                close_sz * 0.5,
                Color::rgba(255, 255, 255, 0.16),
            );
        }
        draw_icon(
            g,
            IconGlyph::Close,
            close_r.x + close_sz * 0.5,
            close_r.y + close_sz * 0.5,
            11.5 * sc,
            Color::hex(0xB4B6C8, 1.0),
        );
        self.hits.push(HitRegion {
            rect: close_r,
            action: UiAction::Collapse,
            pointer: true,
        });

        // 8-Tab Segmented Navigation Pill (anchored cleanly left of Close button!)
        let mut tab_widths = [0.0f32; 8];
        let mut total_nav_w = 6.0 * sc;
        for (idx, tab) in TabId::ALL.iter().enumerate() {
            let w = if *tab == m.active_tab {
                let lbl = tr(lang, tab.key());
                let tw = g.measure_text(lbl, FontKind::Ui, 2, 11.0 * sc, has_rtl(lbl));
                (28.0 * sc + tw + 18.0 * sc).clamp(68.0 * sc, 116.0 * sc)
            } else {
                25.0 * sc
            };
            tab_widths[idx] = w;
            total_nav_w += w + if idx < 7 { 2.0 * sc } else { 0.0 };
        }
        let nav_x = close_r.x - 8.0 * sc - total_nav_w;
        let nav_y = iy;
        let nav_h = 28.0 * sc;
        g.fill_round_rect(
            nav_x,
            nav_y,
            total_nav_w,
            nav_h,
            14.0 * sc,
            Color::rgba(255, 255, 255, 0.07),
        );
        g.draw_round_rect(
            nav_x,
            nav_y,
            total_nav_w,
            nav_h,
            14.0 * sc,
            1.0,
            Color::rgba(255, 255, 255, 0.12),
        );

        let mut cur_x = nav_x + 3.0 * sc;
        for (idx, tab) in TabId::ALL.iter().enumerate() {
            let tw = tab_widths[idx];
            let tr_rect = Rect::new(cur_x, nav_y + 2.0 * sc, tw, nav_h - 4.0 * sc);
            let is_active = *tab == m.active_tab;
            if is_active {
                self.tab_ind_x.target = tr_rect.x;
                self.tab_ind_w.target = tr_rect.w;
                if self.tab_ind_snap || (self.tab_ind_x.value - tr_rect.x).abs() > 350.0 {
                    self.tab_ind_x.set_immediate(tr_rect.x);
                    self.tab_ind_w.set_immediate(tr_rect.w);
                    self.tab_ind_snap = false;
                }
            }
            cur_x += tw + 2.0 * sc;
        }

        // Draw animated sliding active-tab pill indicator
        g.fill_round_rect(
            self.tab_ind_x.value,
            nav_y + 2.0 * sc,
            self.tab_ind_w.value,
            nav_h - 4.0 * sc,
            (nav_h - 4.0 * sc) * 0.5,
            Color::rgba(255, 255, 255, 0.16),
        );
        g.draw_round_rect(
            self.tab_ind_x.value,
            nav_y + 2.0 * sc,
            self.tab_ind_w.value,
            nav_h - 4.0 * sc,
            (nav_h - 4.0 * sc) * 0.5,
            1.0,
            Color::rgba(255, 255, 255, 0.22),
        );

        let mut cur_x = nav_x + 3.0 * sc;
        for (idx, tab) in TabId::ALL.iter().enumerate() {
            let tw = tab_widths[idx];
            let tr_rect = Rect::new(cur_x, nav_y + 2.0 * sc, tw, nav_h - 4.0 * sc);
            let is_active = *tab == m.active_tab;
            let hovered = tr_rect.contains(self.cursor_x, self.cursor_y);
            if !is_active && hovered {
                g.fill_round_rect(
                    tr_rect.x,
                    tr_rect.y,
                    tr_rect.w,
                    tr_rect.h,
                    tr_rect.h * 0.5,
                    Color::rgba(255, 255, 255, 0.08),
                );
            }
            let glyph = match tab {
                TabId::Media => IconGlyph::Note,
                TabId::Mixer => IconGlyph::Mixer,
                TabId::Focus => IconGlyph::Timer,
                TabId::Shelf => IconGlyph::Folder,
                TabId::Clip => IconGlyph::Clipboard,
                TabId::System => IconGlyph::System,
                TabId::Alerts => IconGlyph::Bell,
                TabId::Settings => IconGlyph::Settings,
            };
            let ic_x = if is_active {
                tr_rect.x + 14.0 * sc
            } else {
                tr_rect.x + tr_rect.w * 0.5
            };
            let ic_col = if is_active {
                Color::rgba(255, 255, 255, 1.0)
            } else if hovered {
                Color::hex(0xE8EAF6, 1.0)
            } else {
                Color::hex(0x989AB0, 1.0)
            };
            draw_icon(g, glyph, ic_x, tr_rect.y + tr_rect.h * 0.5, 13.5 * sc, ic_col);

            if is_active {
                let lbl = tr(lang, tab.key());
                g.draw_text(
                    lbl,
                    tr_rect.x + 24.0 * sc,
                    tr_rect.y,
                    (tr_rect.w - 32.0 * sc).max(8.0),
                    tr_rect.h,
                    FontKind::Ui,
                    2,
                    11.0 * sc,
                    AlignX::Center,
                    has_rtl(lbl),
                    Color::rgba(255, 255, 255, 1.0),
                );
            } else if (*tab == TabId::Shelf && !m.shelf.is_empty())
                || (*tab == TabId::Alerts && !m.notifs.is_empty())
            {
                let badge_col = if *tab == TabId::Shelf {
                    Color::hex(0x38BDF8, 1.0)
                } else {
                    Color::hex(0xFF453A, 1.0)
                };
                g.fill_circle(
                    tr_rect.x + tr_rect.w - 4.0 * sc,
                    tr_rect.y + 4.0 * sc,
                    2.6 * sc,
                    badge_col,
                );
            }
            self.hits.push(HitRegion {
                rect: tr_rect,
                action: UiAction::SelectTab(*tab),
                pointer: true,
            });
            cur_x += tw + 2.0 * sc;
        }

        // Page content area
        let content_y = iy + 36.0 * sc;
        let content_h = (py + ph - 12.0 * sc - content_y).max(80.0);
        let area = Rect::new(ix, content_y, iw, content_h);

        match m.active_tab {
            TabId::Media => self.render_media_tab(g, m, area, sc),
            TabId::Mixer => self.render_mixer_tab(g, m, area, sc),
            TabId::Focus => self.render_focus_tab(g, m, area, sc),
            TabId::Shelf => self.render_shelf_tab(g, m, area, sc),
            TabId::Clip => self.render_clip_tab(g, m, area, sc),
            TabId::System => self.render_system_tab(g, m, area, sc),
            TabId::Alerts => self.render_alerts_tab(g, m, area, sc),
            TabId::Settings => self.render_settings_tab(g, m, area, sc),
        }
    }

    fn render_media_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();
        let art_sz = 76.0 * sc;
        let art_rect = Rect::new(area.x, area.y + 2.0 * sc, art_sz, art_sz);
        if let Some(ref bmp) = g.art_bmp {
            g.draw_bitmap_round(bmp, art_rect.x, art_rect.y, art_sz, art_sz, 16.0 * sc, 1.0);
        } else {
            g.fill_linear_round_rect(
                art_rect.x,
                art_rect.y,
                art_sz,
                art_sz,
                16.0 * sc,
                self.accent,
                Color::hex(0x161722, 1.0),
                true,
            );
            draw_icon(
                g,
                IconGlyph::Note,
                art_rect.x + art_sz * 0.5,
                art_rect.y + art_sz * 0.5,
                28.0 * sc,
                Color::rgba(255, 255, 255, 0.92),
            );
        }
        let art_hov = art_rect.contains(self.cursor_x, self.cursor_y);
        g.draw_round_rect(
            art_rect.x,
            art_rect.y,
            art_sz,
            art_sz,
            16.0 * sc,
            1.1,
            Color::rgba(255, 255, 255, if art_hov { 0.36 } else { 0.16 }),
        );
        if m.media.active {
            self.hits.push(HitRegion {
                rect: art_rect,
                action: UiAction::FocusMediaApp,
                pointer: true,
            });
        }

        // Metadata + Session Switcher + 9-bar Spectrum
        let info_x = art_rect.x + art_sz + 14.0 * sc;
        let info_w = (area.x + area.w - info_x).max(60.0);

        // App badge + alternative session chips
        let app_txt = if m.media.active {
            m.media.app.as_str()
        } else {
            "Idle"
        };
        let app_tw = g.measure_text(app_txt, FontKind::Ui, 2, 10.5 * sc, false);
        let badge_w = (app_tw + 16.0 * sc).clamp(44.0 * sc, 130.0 * sc);
        g.fill_round_rect(
            info_x,
            area.y + 4.0 * sc,
            badge_w,
            19.0 * sc,
            9.5 * sc,
            self.accent.with_alpha(0.28),
        );
        g.draw_round_rect(
            info_x,
            area.y + 4.0 * sc,
            badge_w,
            19.0 * sc,
            9.5 * sc,
            1.0,
            self.accent.with_alpha(0.55),
        );
        g.draw_text(
            app_txt,
            info_x + 6.0 * sc,
            area.y + 4.0 * sc,
            badge_w - 12.0 * sc,
            19.0 * sc,
            FontKind::Ui,
            2,
            10.2 * sc,
            AlignX::Center,
            false,
            Color::hex(0xF6F6FC, 1.0),
        );

        let mut sx_cur = info_x + badge_w + 6.0 * sc;
        let spec_zone_w = 56.0 * sc;
        if m.media.sessions.len() > 1 {
            for s in &m.media.sessions {
                if s.app_id == m.media.app_id {
                    continue;
                }
                let sw_txt = g.measure_text(&s.app, FontKind::Ui, 1, 10.0 * sc, false);
                let cw = (sw_txt + 14.0 * sc).clamp(40.0 * sc, 94.0 * sc);
                if sx_cur + cw > area.x + area.w - spec_zone_w {
                    break;
                }
                let cr = Rect::new(sx_cur, area.y + 4.0 * sc, cw, 19.0 * sc);
                let chov = cr.contains(self.cursor_x, self.cursor_y);
                g.fill_round_rect(
                    cr.x,
                    cr.y,
                    cr.w,
                    cr.h,
                    9.5 * sc,
                    Color::rgba(255, 255, 255, if chov { 0.18 } else { 0.09 }),
                );
                g.draw_text(
                    &s.app,
                    cr.x + 5.0 * sc,
                    cr.y,
                    cr.w - 10.0 * sc,
                    cr.h,
                    FontKind::Ui,
                    1,
                    10.0 * sc,
                    AlignX::Center,
                    false,
                    Color::hex(0xC8CADC, 1.0),
                );
                self.hits.push(HitRegion {
                    rect: cr,
                    action: UiAction::MediaSession(s.app_id.clone()),
                    pointer: true,
                });
                sx_cur += cw + 5.0 * sc;
            }
        }

        // 9-bar GPU spectrum on top-right
        let spec_x0 = area.x + area.w - 46.0 * sc;
        let spec_cy = area.y + 14.0 * sc;
        for i in 0..9 {
            let bh = (self.bar_heights[i] * 18.0 * sc).clamp(4.0 * sc, 20.0 * sc);
            g.fill_round_rect(
                spec_x0 + (i as f32) * 5.0 * sc,
                spec_cy - bh * 0.5,
                2.8 * sc,
                bh,
                1.4 * sc,
                self.accent.with_alpha(if m.media.is_playing() { 0.96 } else { 0.45 }),
            );
        }

        // Track title (14.5pt) & Artist (12pt)
        let title_str = if m.media.active {
            if m.media.title.is_empty() {
                m.media.app.clone()
            } else {
                m.media.title.clone()
            }
        } else {
            tr(lang, "no_media").to_string()
        };
        let artist_str = if m.media.active {
            m.media.artist.clone()
        } else {
            tr(lang, "no_media_sub").to_string()
        };
        self.draw_marquee_text(
            g,
            &title_str,
            info_x,
            area.y + 30.0 * sc,
            info_w,
            24.0 * sc,
            14.5 * sc,
            2,
            Color::hex(0xF8F8FD, 1.0),
            m.media.is_playing(),
            false,
        );
        let art_rtl = has_rtl(&artist_str);
        g.draw_text(
            &artist_str,
            info_x,
            area.y + 56.0 * sc,
            info_w,
            20.0 * sc,
            FontKind::Ui,
            0,
            12.0 * sc,
            if art_rtl { AlignX::Right } else { AlignX::Left },
            art_rtl,
            Color::hex(0xA6A8BC, 1.0),
        );

        // Seek bar + timestamps + Output switcher pill
        let dur = m.media.end_sec.max(0.0);
        let pos = m.media.estimated_position();
        let seek_frac = if dur > 0.5 {
            (pos / dur) as f32
        } else {
            0.0
        };
        let seek_y = area.y + 98.0 * sc;
        let shown_seek = self.draw_capsule_slider(
            g,
            SliderKind::MediaSeek,
            Rect::new(area.x, seek_y, area.w, 18.0 * sc),
            seek_frac,
            self.accent,
            4.5 * sc,
            7.5 * sc,
            m.media.can_seek && dur > 0.5,
            sc,
        );
        let shown_pos = if self.active_slider == Some(SliderKind::MediaSeek) && dur > 0.5 {
            shown_seek as f64 * dur
        } else {
            pos
        };
        g.draw_text(
            &fmt_mm_ss(shown_pos),
            area.x,
            seek_y + 18.0 * sc,
            70.0 * sc,
            16.0 * sc,
            FontKind::Mono,
            0,
            10.2 * sc,
            AlignX::Left,
            false,
            Color::hex(0x8A8CA2, 1.0),
        );
        g.draw_text(
            &fmt_mm_ss(dur),
            area.x + area.w - 70.0 * sc,
            seek_y + 18.0 * sc,
            70.0 * sc,
            16.0 * sc,
            FontKind::Mono,
            0,
            10.2 * sc,
            AlignX::Right,
            false,
            Color::hex(0x8A8CA2, 1.0),
        );

        // Center tiny clickable Output Device badge
        let dev_lbl = format!("{} ", m.audio.device_name);
        let dev_tw = g.measure_text(&dev_lbl, FontKind::Ui, 1, 10.0 * sc, false);
        let dev_w = (dev_tw + 18.0 * sc).clamp(64.0 * sc, 210.0 * sc);
        let dev_r = Rect::new(
            area.x + (area.w - dev_w) * 0.5,
            seek_y + 18.0 * sc,
            dev_w,
            17.0 * sc,
        );
        if dev_r.contains(self.cursor_x, self.cursor_y) {
            g.fill_round_rect(
                dev_r.x,
                dev_r.y,
                dev_r.w,
                dev_r.h,
                8.5 * sc,
                Color::rgba(255, 255, 255, 0.12),
            );
        }
        g.draw_text(
            &m.audio.device_name,
            dev_r.x + 6.0 * sc,
            dev_r.y,
            dev_r.w - 12.0 * sc,
            dev_r.h,
            FontKind::Ui,
            1,
            10.0 * sc,
            AlignX::Center,
            false,
            Color::hex(0x989AB2, 1.0),
        );
        self.hits.push(HitRegion {
            rect: dev_r,
            action: UiAction::SelectTab(TabId::Mixer),
            pointer: true,
        });

        // Bottom Transport + Master Volume row
        let row_y = area.y + area.h - 46.0 * sc;
        let cy = row_y + 21.0 * sc;

        let prev_r = Rect::new(area.x, cy - 17.0 * sc, 34.0 * sc, 34.0 * sc);
        let play_r = Rect::new(area.x + 42.0 * sc, cy - 21.0 * sc, 42.0 * sc, 42.0 * sc);
        let next_r = Rect::new(area.x + 92.0 * sc, cy - 17.0 * sc, 34.0 * sc, 34.0 * sc);
        let en_alpha = if m.media.active { 1.0 } else { 0.40 };

        if prev_r.contains(self.cursor_x, self.cursor_y) && m.media.active {
            g.fill_round_rect(
                prev_r.x,
                prev_r.y,
                prev_r.w,
                prev_r.h,
                17.0 * sc,
                Color::rgba(255, 255, 255, 0.16),
            );
        }
        draw_icon(
            g,
            IconGlyph::Prev,
            prev_r.x + 17.0 * sc,
            cy,
            16.5 * sc,
            Color::rgba(244, 244, 252, en_alpha),
        );

        let play_hov = play_r.contains(self.cursor_x, self.cursor_y) && m.media.active;
        g.fill_round_rect(
            play_r.x,
            play_r.y,
            play_r.w,
            play_r.h,
            21.0 * sc,
            Color::rgba(255, 255, 255, if play_hov { 0.24 } else { 0.13 }),
        );
        g.draw_round_rect(
            play_r.x,
            play_r.y,
            play_r.w,
            play_r.h,
            21.0 * sc,
            1.1,
            self.accent.with_alpha(if m.media.active { 0.55 } else { 0.2 }),
        );
        draw_icon(
            g,
            if m.media.is_playing() {
                IconGlyph::Pause
            } else {
                IconGlyph::Play
            },
            play_r.x + 21.0 * sc,
            cy,
            19.0 * sc,
            Color::rgba(255, 255, 255, en_alpha),
        );

        if next_r.contains(self.cursor_x, self.cursor_y) && m.media.active {
            g.fill_round_rect(
                next_r.x,
                next_r.y,
                next_r.w,
                next_r.h,
                17.0 * sc,
                Color::rgba(255, 255, 255, 0.16),
            );
        }
        draw_icon(
            g,
            IconGlyph::Next,
            next_r.x + 17.0 * sc,
            cy,
            16.5 * sc,
            Color::rgba(244, 244, 252, en_alpha),
        );

        if m.media.active {
            self.hits.push(HitRegion {
                rect: prev_r,
                action: UiAction::MediaPrev,
                pointer: true,
            });
            self.hits.push(HitRegion {
                rect: play_r,
                action: UiAction::MediaToggle,
                pointer: true,
            });
            self.hits.push(HitRegion {
                rect: next_r,
                action: UiAction::MediaNext,
                pointer: true,
            });
        }

        // Mute button + Master Volume slider
        let mute_r = Rect::new(area.x + 150.0 * sc, cy - 14.0 * sc, 28.0 * sc, 28.0 * sc);
        if mute_r.contains(self.cursor_x, self.cursor_y) {
            g.fill_round_rect(
                mute_r.x,
                mute_r.y,
                mute_r.w,
                mute_r.h,
                14.0 * sc,
                Color::rgba(255, 255, 255, 0.14),
            );
        }
        draw_icon(
            g,
            if m.audio.muted {
                IconGlyph::Muted
            } else {
                IconGlyph::Speaker
            },
            mute_r.x + 14.0 * sc,
            cy,
            15.0 * sc,
            if m.audio.muted {
                Color::hex(0xFF453A, 1.0)
            } else {
                Color::hex(0xB8BACD, 1.0)
            },
        );
        self.hits.push(HitRegion {
            rect: mute_r,
            action: UiAction::ToggleMute,
            pointer: true,
        });

        let vol_x = mute_r.x + 36.0 * sc;
        let vol_w = (area.x + area.w - 44.0 * sc - vol_x).max(60.0);
        let vol_val = if m.audio.muted { 0.0 } else { m.audio.volume };
        let shown_v = self.draw_capsule_slider(
            g,
            SliderKind::MasterVolume,
            Rect::new(vol_x, cy - 10.0 * sc, vol_w, 20.0 * sc),
            vol_val,
            if m.audio.muted {
                Color::hex(0xFF453A, 1.0)
            } else {
                Color::hex(0xEBEBF6, 1.0)
            },
            5.0 * sc,
            8.0 * sc,
            true,
            sc,
        );
        let v_dragging = self.active_slider == Some(SliderKind::MasterVolume);
        let v_txt = if m.audio.muted && !v_dragging {
            "Mute".into()
        } else {
            format!("{}%", (shown_v * 100.0).round() as i32)
        };
        g.draw_text(
            &v_txt,
            area.x + area.w - 40.0 * sc,
            cy - 9.0 * sc,
            40.0 * sc,
            18.0 * sc,
            FontKind::Mono,
            2,
            11.0 * sc,
            AlignX::Right,
            false,
            if m.audio.muted && !v_dragging {
                Color::hex(0xFF453A, 1.0)
            } else {
                Color::hex(0xB8BACD, 1.0)
            },
        );
    }

    fn render_mixer_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();

        // Top Bar: One-click Audio Output Device Switcher Strip!
        let dev_bar_r = Rect::new(area.x, area.y, area.w, 28.0 * sc);
        let out_lbl = tr(lang, "output_device");
        let lbl_w = g.measure_text(out_lbl, FontKind::Ui, 2, 11.5 * sc, has_rtl(out_lbl)) + 8.0 * sc;
        g.draw_text(
            out_lbl,
            dev_bar_r.x,
            dev_bar_r.y,
            lbl_w.min(110.0 * sc),
            26.0 * sc,
            FontKind::Ui,
            2,
            11.5 * sc,
            AlignX::Left,
            has_rtl(out_lbl),
            Color::hex(0xEAEAF6, 1.0),
        );

        let chips_x = area.x + lbl_w.min(110.0 * sc) + 8.0 * sc;
        let chips_w = (area.x + area.w - chips_x).max(80.0);
        let chips_rect = Rect::new(chips_x, area.y, chips_w, 26.0 * sc);
        let dev_scroll = self.scrolls.get(&ScrollZone::AudioDevices).copied().unwrap_or(0.0);

        g.push_clip_rect(chips_rect.x, chips_rect.y, chips_rect.w, chips_rect.h);
        let mut cx = chips_rect.x - dev_scroll;
        let mut total_chips_w = 0.0f32;
        for dev in &m.audio.devices {
            let short = dev.name.split(" (").next().unwrap_or(&dev.name);
            let tw = g.measure_text(short, FontKind::Ui, 1, 10.5 * sc, false);
            let cw = (tw + 20.0 * sc).clamp(52.0 * sc, 150.0 * sc);
            let cr = Rect::new(cx, chips_rect.y + 1.0 * sc, cw, 24.0 * sc);
            let hov = chips_rect.contains(self.cursor_x, self.cursor_y)
                && cr.contains(self.cursor_x, self.cursor_y);
            g.fill_round_rect(
                cr.x,
                cr.y,
                cr.w,
                cr.h,
                12.0 * sc,
                if dev.is_default {
                    self.accent.with_alpha(0.32)
                } else if hov {
                    Color::rgba(255, 255, 255, 0.16)
                } else {
                    Color::rgba(255, 255, 255, 0.07)
                },
            );
            g.draw_round_rect(
                cr.x,
                cr.y,
                cr.w,
                cr.h,
                12.0 * sc,
                1.0,
                if dev.is_default {
                    self.accent.with_alpha(0.85)
                } else {
                    Color::rgba(255, 255, 255, 0.12)
                },
            );
            g.draw_text(
                short,
                cr.x + 8.0 * sc,
                cr.y,
                cr.w - 16.0 * sc,
                cr.h,
                FontKind::Ui,
                if dev.is_default { 2 } else { 1 },
                10.5 * sc,
                AlignX::Center,
                false,
                if dev.is_default {
                    Color::rgba(255, 255, 255, 1.0)
                } else {
                    Color::hex(0xB4B6C8, 1.0)
                },
            );
            if cr.x + cr.w > chips_rect.x && cr.x < chips_rect.x + chips_rect.w {
                self.hits.push(HitRegion {
                    rect: Rect::new(
                        cr.x.max(chips_rect.x),
                        cr.y,
                        (cr.x + cr.w).min(chips_rect.x + chips_rect.w) - cr.x.max(chips_rect.x),
                        cr.h,
                    ),
                    action: UiAction::SelectAudioDevice(dev.id.clone()),
                    pointer: true,
                });
            }
            cx += cw + 6.0 * sc;
            total_chips_w += cw + 6.0 * sc;
        }
        g.pop_clip_rect();
        self.scroll_zones.push(ScrollRegion {
            zone: ScrollZone::AudioDevices,
            rect: chips_rect,
            max_scroll: (total_chips_w - chips_w).max(0.0),
        });

        // Per-App Sessions Vertical List
        let list_r = Rect::new(
            area.x,
            area.y + 34.0 * sc,
            area.w,
            (area.h - 34.0 * sc).max(60.0),
        );
        if m.audio.app_sessions.is_empty() {
            let empty_msg = tr(lang, "no_audio_apps");
            g.draw_text(
                empty_msg,
                list_r.x,
                list_r.y,
                list_r.w,
                list_r.h,
                FontKind::Ui,
                0,
                12.0 * sc,
                AlignX::Center,
                has_rtl(empty_msg),
                Color::hex(0x7E8096, 1.0),
            );
            return;
        }

        let row_h = 36.0 * sc;
        let gap = 6.0 * sc;
        let total_h = (m.audio.app_sessions.len() as f32) * (row_h + gap) - gap;
        let max_s = (total_h - list_r.h).max(0.0);
        let cur_s = self
            .scrolls
            .get(&ScrollZone::MixerList)
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, max_s);
        self.scrolls.insert(ScrollZone::MixerList, cur_s);

        g.push_clip_rect(list_r.x, list_r.y, list_r.w, list_r.h);
        let row_w = list_r.w - if max_s > 1.0 { 10.0 * sc } else { 0.0 };
        for (i, sess) in m.audio.app_sessions.iter().enumerate() {
            let ry = list_r.y + (i as f32) * (row_h + gap) - cur_s;
            if ry + row_h < list_r.y || ry > list_r.y + list_r.h {
                continue;
            }
            let rr = Rect::new(list_r.x, ry, row_w, row_h);
            g.fill_round_rect(rr.x, rr.y, rr.w, rr.h, 10.0 * sc, Color::rgba(255, 255, 255, 0.065));
            // Real-time peak glow meter inside row
            if sess.peak > 0.01 {
                g.fill_round_rect(
                    rr.x,
                    rr.y,
                    rr.w * sess.peak.clamp(0.0, 1.0),
                    rr.h,
                    10.0 * sc,
                    self.accent.with_alpha(0.16),
                );
            }
            g.draw_round_rect(rr.x, rr.y, rr.w, rr.h, 10.0 * sc, 1.0, Color::rgba(255, 255, 255, 0.11));

            let cy = ry + row_h * 0.5;
            let mr = Rect::new(rr.x + 8.0 * sc, cy - 12.0 * sc, 24.0 * sc, 24.0 * sc);
            if list_r.contains(self.cursor_x, self.cursor_y) && mr.contains(self.cursor_x, self.cursor_y) {
                g.fill_round_rect(mr.x, mr.y, mr.w, mr.h, 12.0 * sc, Color::rgba(255, 255, 255, 0.16));
            }
            draw_icon(
                g,
                if sess.muted {
                    IconGlyph::Muted
                } else {
                    IconGlyph::Speaker
                },
                mr.x + 12.0 * sc,
                cy,
                13.5 * sc,
                if sess.muted {
                    Color::hex(0xFF453A, 1.0)
                } else {
                    Color::hex(0xB4B6C8, 1.0)
                },
            );
            if list_r.contains(self.cursor_x, self.cursor_y) {
                self.hits.push(HitRegion {
                    rect: mr,
                    action: UiAction::ToggleAppMute(sess.pid),
                    pointer: true,
                });
            }

            g.draw_text(
                &sess.name,
                rr.x + 38.0 * sc,
                rr.y,
                108.0 * sc,
                rr.h,
                FontKind::Ui,
                1,
                11.5 * sc,
                AlignX::Left,
                false,
                Color::hex(0xF2F2FA, 1.0),
            );

            let sl_x = rr.x + 154.0 * sc;
            let sl_w = (rr.x + rr.w - 48.0 * sc - sl_x).max(60.0);
            let shown_v = self.draw_capsule_slider(
                g,
                SliderKind::AppVolume(sess.pid),
                Rect::new(sl_x, cy - 10.0 * sc, sl_w, 20.0 * sc),
                sess.volume,
                if sess.muted {
                    Color::hex(0xFF453A, 1.0)
                } else {
                    Color::hex(0x8A6EFF, 1.0)
                },
                5.0 * sc,
                8.0 * sc,
                true,
                sc,
            );
            let dragging = self.active_slider == Some(SliderKind::AppVolume(sess.pid));
            let txt = if sess.muted && !dragging {
                "Mute".into()
            } else {
                format!("{}%", (shown_v * 100.0).round() as i32)
            };
            g.draw_text(
                &txt,
                rr.x + rr.w - 44.0 * sc,
                rr.y,
                36.0 * sc,
                rr.h,
                FontKind::Mono,
                2,
                11.0 * sc,
                AlignX::Right,
                false,
                if sess.muted && !dragging {
                    Color::hex(0xFF453A, 1.0)
                } else {
                    Color::hex(0xB4B6C8, 1.0)
                },
            );
        }
        g.pop_clip_rect();
        if max_s > 1.0 {
            self.draw_scrollbar(g, list_r, cur_s, max_s, sc);
        }
        self.scroll_zones.push(ScrollRegion {
            zone: ScrollZone::MixerList,
            rect: list_r,
            max_scroll: max_s,
        });
    }

    fn render_focus_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();
        let ring_r = 30.0 * sc;
        let ring_cx = area.x + 36.0 * sc;
        let ring_cy = area.y + 46.0 * sc;
        g.draw_arc(
            ring_cx,
            ring_cy,
            ring_r,
            0.0,
            359.5,
            5.0 * sc,
            Color::rgba(255, 255, 255, 0.16),
        );
        g.draw_arc(
            ring_cx,
            ring_cy,
            ring_r,
            -90.0,
            m.timer.progress() * 360.0,
            5.0 * sc,
            if m.timer.running {
                Color::hex(0xFF9F0A, 1.0)
            } else {
                Color::hex(0x888AA0, 1.0)
            },
        );

        let dig_x = area.x + 82.0 * sc;
        g.draw_text(
            &m.timer.formatted(),
            dig_x,
            area.y + 12.0 * sc,
            152.0 * sc,
            34.0 * sc,
            FontKind::Mono,
            2,
            28.0 * sc,
            AlignX::Left,
            false,
            Color::hex(0xF8F8FD, 1.0),
        );

        // Mode segmented pills: Timer / Stopwatch
        let mut mx = dig_x;
        for (mode, key) in [
            (TimerMode::Countdown, "timer_mode"),
            (TimerMode::Stopwatch, "stopwatch"),
        ] {
            let lbl = tr(lang, key);
            let w = (g.measure_text(lbl, FontKind::Ui, 1, 11.0 * sc, has_rtl(lbl)) + 18.0 * sc)
                .max(60.0 * sc);
            let mr = Rect::new(mx, area.y + 52.0 * sc, w, 23.0 * sc);
            let active = m.timer.mode == mode;
            g.fill_round_rect(
                mr.x,
                mr.y,
                mr.w,
                mr.h,
                11.0 * sc,
                if active {
                    Color::hex(0xFF9F0A, 0.88)
                } else {
                    Color::rgba(255, 255, 255, 0.10)
                },
            );
            g.draw_text(
                lbl,
                mr.x,
                mr.y,
                mr.w,
                mr.h,
                FontKind::Ui,
                1,
                11.0 * sc,
                AlignX::Center,
                has_rtl(lbl),
                Color::rgba(255, 255, 255, 1.0),
            );
            self.hits.push(HitRegion {
                rect: mr,
                action: UiAction::TimerMode(mode),
                pointer: true,
            });
            mx += w + 6.0 * sc;
        }

        // Right Column: Presets + Controls
        let px0 = area.x + area.w - 228.0 * sc;
        for (i, mins) in [5, 15, 25, 45].into_iter().enumerate() {
            let pr = Rect::new(px0 + (i as f32) * 58.0 * sc, area.y + 12.0 * sc, 52.0 * sc, 26.0 * sc);
            let hov = pr.contains(self.cursor_x, self.cursor_y);
            g.fill_round_rect(
                pr.x,
                pr.y,
                pr.w,
                pr.h,
                13.0 * sc,
                Color::rgba(255, 255, 255, if hov { 0.18 } else { 0.085 }),
            );
            g.draw_round_rect(
                pr.x,
                pr.y,
                pr.w,
                pr.h,
                13.0 * sc,
                1.0,
                Color::rgba(255, 255, 255, 0.14),
            );
            let lbl = format!("{mins}m");
            g.draw_text(
                &lbl,
                pr.x,
                pr.y,
                pr.w,
                pr.h,
                FontKind::Ui,
                1,
                11.0 * sc,
                AlignX::Center,
                false,
                Color::hex(0xF2F2FA, 1.0),
            );
            self.hits.push(HitRegion {
                rect: pr,
                action: UiAction::TimerPreset(mins),
                pointer: true,
            });
        }

        let ctrl_y = area.y + 46.0 * sc;
        let m1 = Rect::new(px0, ctrl_y, 44.0 * sc, 28.0 * sc);
        let p1 = Rect::new(px0 + 50.0 * sc, ctrl_y, 44.0 * sc, 28.0 * sc);
        let st_lbl = if m.timer.running {
            tr(lang, "pause")
        } else if m.timer.active {
            tr(lang, "resume")
        } else {
            tr(lang, "start")
        };
        let st_r = Rect::new(px0 + 100.0 * sc, ctrl_y, 70.0 * sc, 28.0 * sc);
        let rs_r = Rect::new(px0 + 176.0 * sc, ctrl_y, 50.0 * sc, 28.0 * sc);

        self.draw_pill_btn(g, m1, "-1m", false, Color::rgba(255, 255, 255, 0.09), sc, UiAction::TimerAdjust(-1));
        self.draw_pill_btn(g, p1, "+1m", false, Color::rgba(255, 255, 255, 0.09), sc, UiAction::TimerAdjust(1));
        self.draw_pill_btn(g, st_r, st_lbl, false, Color::hex(0xFF9F0A, 0.90), sc, UiAction::TimerToggle);
        self.draw_pill_btn(
            g,
            rs_r,
            tr(lang, "reset"),
            false,
            Color::rgba(255, 255, 255, 0.09),
            sc,
            UiAction::TimerReset,
        );

        // Subtle divider + Quick Scratchpad & Math Evaluator row at bottom
        g.draw_line(
            area.x,
            area.y + area.h - 74.0 * sc,
            area.x + area.w,
            area.y + area.h - 74.0 * sc,
            1.0,
            Color::rgba(255, 255, 255, 0.08),
        );
        let cap = tr(lang, "quick_note");
        g.draw_text(
            cap,
            area.x,
            area.y + area.h - 68.0 * sc,
            area.w,
            18.0 * sc,
            FontKind::Ui,
            1,
            10.5 * sc,
            if has_rtl(cap) { AlignX::Right } else { AlignX::Left },
            has_rtl(cap),
            Color::hex(0x888AA0, 1.0),
        );
        let note_y = area.y + area.h - 46.0 * sc;
        let has_calc = !m.calc_result.is_empty();
        let calc_w = if has_calc {
            (g.measure_text(&m.calc_result, FontKind::Mono, 2, 12.0 * sc, false) + 24.0 * sc)
                .clamp(76.0 * sc, 180.0 * sc)
        } else {
            0.0
        };
        let note_w = area.w - if has_calc { calc_w + 8.0 * sc } else { 0.0 };
        let nr = Rect::new(area.x, note_y, note_w, 38.0 * sc);
        self.note_rect = Some(nr);
        g.fill_round_rect(nr.x, nr.y, nr.w, nr.h, 11.0 * sc, Color::rgba(255, 255, 255, 0.08));
        g.draw_round_rect(
            nr.x,
            nr.y,
            nr.w,
            nr.h,
            11.0 * sc,
            1.1,
            if m.note_focused {
                Color::hex(0xFF9F0A, 0.72)
            } else {
                Color::rgba(255, 255, 255, 0.14)
            },
        );
        self.hits.push(HitRegion {
            rect: nr,
            action: UiAction::FocusScratchpad,
            pointer: false,
        });

        let pad = 12.0 * sc;
        if m.note_text.is_empty() && !m.note_focused {
            let ph_txt = tr(lang, "quick_note");
            g.draw_text(
                ph_txt,
                nr.x + pad,
                nr.y,
                nr.w - pad * 2.0,
                nr.h,
                FontKind::Ui,
                0,
                11.5 * sc,
                if has_rtl(ph_txt) { AlignX::Right } else { AlignX::Left },
                has_rtl(ph_txt),
                Color::hex(0x76788C, 1.0),
            );
        } else {
            let rtl = has_rtl(&m.note_text);
            g.draw_text(
                &m.note_text,
                nr.x + pad,
                nr.y,
                nr.w - pad * 2.0,
                nr.h,
                FontKind::Ui,
                0,
                12.0 * sc,
                if rtl { AlignX::Right } else { AlignX::Left },
                rtl,
                Color::hex(0xF4F4FA, 1.0),
            );
            // Draw blinking caret when focused (on LTR prefix width)
            if m.note_focused && (self.anim_time * 2.0) as i32 % 2 == 0 {
                let prefix: String = m.note_text.chars().take(m.note_cursor).collect();
                let pw_cur = g.measure_text(&prefix, FontKind::Ui, 0, 12.0 * sc, rtl);
                let cx = if rtl {
                    (nr.x + nr.w - pad - pw_cur).max(nr.x + pad)
                } else {
                    (nr.x + pad + pw_cur).min(nr.x + nr.w - pad)
                };
                g.draw_line(
                    cx,
                    nr.y + 9.0 * sc,
                    cx,
                    nr.y + nr.h - 9.0 * sc,
                    1.5,
                    Color::hex(0xFF9F0A, 1.0),
                );
            }
        }

        if has_calc {
            let cr = Rect::new(nr.x + nr.w + 8.0 * sc, note_y + 1.0 * sc, calc_w, 36.0 * sc);
            let chov = cr.contains(self.cursor_x, self.cursor_y);
            g.fill_round_rect(
                cr.x,
                cr.y,
                cr.w,
                cr.h,
                11.0 * sc,
                Color::hex(0xFF9F0A, if chov { 1.0 } else { 0.88 }),
            );
            g.draw_text(
                &m.calc_result,
                cr.x + 8.0 * sc,
                cr.y,
                cr.w - 16.0 * sc,
                cr.h,
                FontKind::Mono,
                2,
                12.0 * sc,
                AlignX::Center,
                false,
                Color::rgba(255, 255, 255, 1.0),
            );
            self.hits.push(HitRegion {
                rect: cr,
                action: UiAction::CopyCalc,
                pointer: true,
            });
        }
    }

    fn render_shelf_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();
        let hdr = tr(lang, "drop_hint");
        g.draw_text(
            hdr,
            area.x,
            area.y,
            190.0 * sc,
            24.0 * sc,
            FontKind::Ui,
            1,
            11.5 * sc,
            AlignX::Left,
            has_rtl(hdr),
            Color::hex(0xC8CADC, 1.0),
        );

        // Action buttons right-aligned: Clear, Copy Paths, Zip, Drag All, +
        let mut bx = area.x + area.w;
        for (lbl, accent_fill, cond, action) in [
            (tr(lang, "clear_all").to_string(), false, true, UiAction::ShelfClear),
            (tr(lang, "copy_paths").to_string(), false, true, UiAction::ShelfCopyPaths),
            (tr(lang, "zip_all").to_string(), false, !m.shelf.is_empty(), UiAction::ShelfZip),
            (
                format!("{} ({})", tr(lang, "drag_all"), m.shelf.len()),
                true,
                !m.shelf.is_empty(),
                UiAction::ShelfDragAll,
            ),
            ("+".to_string(), true, true, UiAction::ShelfAddBrowse),
        ] {
            if !cond {
                continue;
            }
            let w = if lbl == "+" {
                26.0 * sc
            } else {
                (g.measure_text(&lbl, FontKind::Ui, 1, 11.0 * sc, has_rtl(&lbl)) + 16.0 * sc)
                    .max(40.0 * sc)
            };
            bx -= w;
            let br = Rect::new(bx, area.y, w, 24.0 * sc);
            let bg = if accent_fill {
                Color::hex(0x38BDF8, 0.88)
            } else {
                Color::rgba(255, 255, 255, 0.10)
            };
            self.draw_pill_btn(g, br, &lbl, false, bg, sc, action);
            bx -= 5.0 * sc;
        }

        let box_r = Rect::new(area.x, area.y + 32.0 * sc, area.w, (area.h - 32.0 * sc).max(60.0));
        g.fill_round_rect(
            box_r.x,
            box_r.y,
            box_r.w,
            box_r.h,
            13.0 * sc,
            Color::rgba(255, 255, 255, 0.055),
        );
        g.draw_round_rect(
            box_r.x,
            box_r.y,
            box_r.w,
            box_r.h,
            13.0 * sc,
            1.1,
            if self.drag_over_files {
                Color::hex(0x38BDF8, 0.85)
            } else {
                Color::rgba(255, 255, 255, 0.14)
            },
        );

        if m.shelf.is_empty() {
            let sub = tr(lang, "drop_sub");
            g.draw_text(
                sub,
                box_r.x + 12.0 * sc,
                box_r.y,
                box_r.w - 24.0 * sc,
                box_r.h,
                FontKind::Ui,
                0,
                12.0 * sc,
                AlignX::Center,
                has_rtl(sub),
                Color::hex(0x7E8096, 1.0),
            );
            return;
        }

        let card_w = 108.0 * sc;
        let card_gap = 8.0 * sc;
        let card_h = (box_r.h - 18.0 * sc).max(70.0);
        let total_w = (m.shelf.len() as f32) * (card_w + card_gap) - card_gap;
        let max_s = (total_w - (box_r.w - 16.0 * sc)).max(0.0);
        let cur_s = self
            .scrolls
            .get(&ScrollZone::ShelfList)
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, max_s);
        self.scrolls.insert(ScrollZone::ShelfList, cur_s);

        let inner_r = Rect::new(box_r.x + 8.0 * sc, box_r.y + 8.0 * sc, box_r.w - 16.0 * sc, card_h);
        g.push_clip_rect(inner_r.x, inner_r.y, inner_r.w, inner_r.h);
        for (i, item) in m.shelf.iter().enumerate() {
            let cx = inner_r.x + (i as f32) * (card_w + card_gap) - cur_s;
            if cx + card_w < inner_r.x || cx > inner_r.x + inner_r.w {
                continue;
            }
            let cr = Rect::new(cx, inner_r.y, card_w, card_h - 6.0 * sc);
            let hov = inner_r.contains(self.cursor_x, self.cursor_y)
                && cr.contains(self.cursor_x, self.cursor_y);
            g.fill_round_rect(
                cr.x,
                cr.y,
                cr.w,
                cr.h,
                11.0 * sc,
                Color::rgba(255, 255, 255, if hov { 0.13 } else { 0.08 }),
            );
            g.draw_round_rect(
                cr.x,
                cr.y,
                cr.w,
                cr.h,
                11.0 * sc,
                1.0,
                Color::rgba(255, 255, 255, if hov { 0.24 } else { 0.13 }),
            );

            // Real OS shell thumbnail/icon
            let ic_bmp = g.ensure_shelf_icon(&item.path);
            let ic_sz = 38.0 * sc;
            if let Some(ref bmp) = ic_bmp {
                g.draw_bitmap_round(bmp, cr.x + 8.0 * sc, cr.y + 8.0 * sc, ic_sz, ic_sz, 7.0 * sc, 1.0);
            } else {
                draw_icon(
                    g,
                    IconGlyph::Folder,
                    cr.x + 27.0 * sc,
                    cr.y + 27.0 * sc,
                    28.0 * sc,
                    Color::hex(0x38BDF8, 1.0),
                );
            }

            g.draw_text(
                &item.name,
                cr.x + 8.0 * sc,
                cr.y + 52.0 * sc,
                cr.w - 16.0 * sc,
                18.0 * sc,
                FontKind::Ui,
                1,
                11.0 * sc,
                AlignX::Left,
                has_rtl(&item.name),
                Color::hex(0xF2F2FA, 1.0),
            );
            g.draw_text(
                &item.size_text,
                cr.x + 8.0 * sc,
                cr.y + 70.0 * sc,
                cr.w - 16.0 * sc,
                16.0 * sc,
                FontKind::Mono,
                0,
                10.0 * sc,
                AlignX::Left,
                false,
                Color::hex(0x8E90A4, 1.0),
            );

            // Remove button
            let rm_r = Rect::new(cr.x + cr.w - 23.0 * sc, cr.y + 5.0 * sc, 18.0 * sc, 18.0 * sc);
            if inner_r.contains(self.cursor_x, self.cursor_y) && rm_r.contains(self.cursor_x, self.cursor_y) {
                g.fill_round_rect(rm_r.x, rm_r.y, rm_r.w, rm_r.h, 9.0 * sc, Color::rgba(255, 255, 255, 0.22));
            }
            draw_icon(
                g,
                IconGlyph::Close,
                rm_r.x + 9.0 * sc,
                rm_r.y + 9.0 * sc,
                9.5 * sc,
                Color::hex(0xC2C4D4, 1.0),
            );
            if inner_r.contains(self.cursor_x, self.cursor_y) {
                self.hits.push(HitRegion {
                    rect: cr,
                    action: UiAction::ShelfDragOne(item.path.clone()),
                    pointer: true,
                });
                self.hits.push(HitRegion {
                    rect: rm_r,
                    action: UiAction::ShelfRemove(item.path.clone()),
                    pointer: true,
                });
            }
        }
        g.pop_clip_rect();
        self.scroll_zones.push(ScrollRegion {
            zone: ScrollZone::ShelfList,
            rect: box_r,
            max_scroll: max_s,
        });
    }

    fn render_clip_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();
        let hdr = tr(lang, "tab_clip");
        g.draw_text(
            hdr,
            area.x,
            area.y,
            120.0 * sc,
            24.0 * sc,
            FontKind::Ui,
            2,
            12.0 * sc,
            AlignX::Left,
            has_rtl(hdr),
            Color::hex(0xEAEAF5, 1.0),
        );

        if m.just_copied_until
            .is_some_and(|t| t > std::time::Instant::now())
        {
            g.draw_text(
                tr(lang, "copied"),
                area.x + area.w - 140.0 * sc,
                area.y,
                72.0 * sc,
                24.0 * sc,
                FontKind::Ui,
                2,
                11.0 * sc,
                AlignX::Right,
                has_rtl(tr(lang, "copied")),
                Color::hex(0x30D158, 1.0),
            );
        }

        let clr_lbl = tr(lang, "clear_all");
        let clr_w = (g.measure_text(clr_lbl, FontKind::Ui, 1, 11.0 * sc, has_rtl(clr_lbl)) + 16.0 * sc).max(46.0 * sc);
        let clr_r = Rect::new(area.x + area.w - clr_w, area.y, clr_w, 22.0 * sc);
        self.draw_pill_btn(g, clr_r, clr_lbl, false, Color::rgba(255, 255, 255, 0.09), sc, UiAction::ClipClear);

        let list_r = Rect::new(area.x, area.y + 30.0 * sc, area.w, (area.h - 30.0 * sc).max(60.0));
        if m.clips.is_empty() {
            let empty = tr(lang, "no_clipboard");
            g.draw_text(
                empty,
                list_r.x,
                list_r.y,
                list_r.w,
                list_r.h,
                FontKind::Ui,
                0,
                12.0 * sc,
                AlignX::Center,
                has_rtl(empty),
                Color::hex(0x7E8096, 1.0),
            );
            return;
        }

        let row_h = 36.0 * sc;
        let gap = 5.0 * sc;
        let total_h = (m.clips.len() as f32) * (row_h + gap) - gap;
        let max_s = (total_h - list_r.h).max(0.0);
        let cur_s = self
            .scrolls
            .get(&ScrollZone::ClipList)
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, max_s);
        self.scrolls.insert(ScrollZone::ClipList, cur_s);

        g.push_clip_rect(list_r.x, list_r.y, list_r.w, list_r.h);
        let row_w = list_r.w - if max_s > 1.0 { 10.0 * sc } else { 0.0 };
        for (i, item) in m.clips.iter().enumerate() {
            let ry = list_r.y + (i as f32) * (row_h + gap) - cur_s;
            if ry + row_h < list_r.y || ry > list_r.y + list_r.h {
                continue;
            }
            let rr = Rect::new(list_r.x, ry, row_w, row_h);
            let hov = list_r.contains(self.cursor_x, self.cursor_y) && rr.contains(self.cursor_x, self.cursor_y);
            g.fill_round_rect(
                rr.x,
                rr.y,
                rr.w,
                rr.h,
                10.0 * sc,
                Color::rgba(255, 255, 255, if hov { 0.11 } else { 0.07 }),
            );
            g.draw_round_rect(
                rr.x,
                rr.y,
                rr.w,
                rr.h,
                10.0 * sc,
                1.0,
                if item.pinned {
                    Color::hex(0xFF9F0A, 0.45)
                } else {
                    Color::rgba(255, 255, 255, 0.11)
                },
            );

            let cy = ry + row_h * 0.5;
            let pin_r = Rect::new(rr.x + 7.0 * sc, cy - 11.0 * sc, 22.0 * sc, 22.0 * sc);
            draw_icon(
                g,
                IconGlyph::Pin,
                pin_r.x + 11.0 * sc,
                cy,
                12.5 * sc,
                if item.pinned {
                    Color::hex(0xFF9F0A, 1.0)
                } else {
                    Color::hex(0x6E7084, 1.0)
                },
            );

            let copy_r = Rect::new(rr.x + rr.w - 50.0 * sc, cy - 11.0 * sc, 22.0 * sc, 22.0 * sc);
            let del_r = Rect::new(rr.x + rr.w - 26.0 * sc, cy - 10.0 * sc, 20.0 * sc, 20.0 * sc);
            draw_icon(g, IconGlyph::Copy, copy_r.x + 11.0 * sc, cy, 12.0 * sc, Color::hex(0x38BDF8, 1.0));
            draw_icon(g, IconGlyph::Close, del_r.x + 10.0 * sc, cy, 10.0 * sc, Color::hex(0xA2A4B6, 1.0));

            g.draw_text(
                &item.time_str,
                rr.x + rr.w - 92.0 * sc,
                rr.y,
                38.0 * sc,
                rr.h,
                FontKind::Mono,
                0,
                10.0 * sc,
                AlignX::Right,
                false,
                Color::hex(0x76788C, 1.0),
            );

            let clean_txt = item.text.replace(['\r', '\n'], " ");
            let rtl = has_rtl(&clean_txt);
            g.draw_text(
                &clean_txt,
                rr.x + 34.0 * sc,
                rr.y,
                (rr.w - 130.0 * sc).max(40.0),
                rr.h,
                FontKind::Ui,
                0,
                11.2 * sc,
                if rtl { AlignX::Right } else { AlignX::Left },
                rtl,
                Color::hex(0xF0F0FA, 1.0),
            );

            if list_r.contains(self.cursor_x, self.cursor_y) {
                self.hits.push(HitRegion {
                    rect: rr,
                    action: UiAction::ClipCopy(item.id),
                    pointer: true,
                });
                self.hits.push(HitRegion {
                    rect: pin_r,
                    action: UiAction::ClipPin(item.id),
                    pointer: true,
                });
                self.hits.push(HitRegion {
                    rect: copy_r,
                    action: UiAction::ClipCopy(item.id),
                    pointer: true,
                });
                self.hits.push(HitRegion {
                    rect: del_r,
                    action: UiAction::ClipRemove(item.id),
                    pointer: true,
                });
            }
        }
        g.pop_clip_rect();
        if max_s > 1.0 {
            self.draw_scrollbar(g, list_r, cur_s, max_s, sc);
        }
        self.scroll_zones.push(ScrollRegion {
            zone: ScrollZone::ClipList,
            rect: list_r,
            max_scroll: max_s,
        });
    }

    fn render_system_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();
        let col_w = (area.w - 10.0 * sc) * 0.5;
        let card_h = 74.0 * sc;

        let cpu_val = format!("{}%", m.sys.cpu_pct.round() as i32);
        let ram_val = format!("{}%", m.sys.ram_pct.round() as i32);
        let ram_sub = format!("{:.1} / {:.1} GB", m.sys.ram_used_gb, m.sys.ram_total_gb);
        let gpu_pct = m.sys.gpu_pct.unwrap_or(0.0);
        let gpu_val = if let Some(gp) = m.sys.gpu_pct {
            format!("{}%", gp.round() as i32)
        } else {
            "—".into()
        };
        let gpu_sub = match (m.sys.gpu_temp, m.sys.gpu_vram_pct) {
            (Some(t), Some(vr)) => format!("{t}°C  •  VRAM {}%", vr.round() as i32),
            (Some(t), None) => format!("{t}°C"),
            _ => "Integrated".into(),
        };
        let net_val = format!("↓ {}", fmt_net(m.sys.net_down_kbps));
        let net_sub = format!("↑ {}", fmt_net(m.sys.net_up_kbps));
        let net_ratio = ((m.sys.net_down_kbps + m.sys.net_up_kbps) / 5120.0).min(1.0) as f32;

        let cards = [
            (0, 0, tr(lang, "cpu"), cpu_val, String::new(), m.sys.cpu_pct / 100.0, Color::hex(0x38BDF8, 1.0)),
            (1, 0, tr(lang, "ram"), ram_val, ram_sub, m.sys.ram_pct / 100.0, Color::hex(0xA855F7, 1.0)),
            (0, 1, tr(lang, "gpu"), gpu_val, gpu_sub, gpu_pct / 100.0, Color::hex(0x30D158, 1.0)),
            (1, 1, tr(lang, "net"), net_val, net_sub, net_ratio, Color::hex(0xFF9F0A, 1.0)),
        ];

        for (cx_i, cy_i, title, val, sub, ratio, bar_col) in cards {
            let x = area.x + (cx_i as f32) * (col_w + 10.0 * sc);
            let y = area.y + (cy_i as f32) * (card_h + 10.0 * sc);
            g.fill_round_rect(x, y, col_w, card_h, 12.0 * sc, Color::rgba(255, 255, 255, 0.068));
            g.draw_round_rect(x, y, col_w, card_h, 12.0 * sc, 1.0, Color::rgba(255, 255, 255, 0.12));

            g.draw_text(
                title,
                x + 12.0 * sc,
                y + 8.0 * sc,
                col_w * 0.48,
                18.0 * sc,
                FontKind::Ui,
                1,
                11.0 * sc,
                AlignX::Left,
                has_rtl(title),
                Color::hex(0x9EA0B4, 1.0),
            );
            g.draw_text(
                &val,
                x + col_w * 0.42,
                y + 7.0 * sc,
                col_w * 0.58 - 12.0 * sc,
                20.0 * sc,
                FontKind::Mono,
                2,
                12.5 * sc,
                AlignX::Right,
                false,
                Color::hex(0xF6F6FC, 1.0),
            );

            let bx = x + 12.0 * sc;
            let bw = col_w - 24.0 * sc;
            let by = y + 34.0 * sc;
            g.fill_round_rect(bx, by, bw, 5.5 * sc, 2.75 * sc, Color::rgba(255, 255, 255, 0.14));
            g.fill_round_rect(bx, by, bw * ratio.clamp(0.0, 1.0), 5.5 * sc, 2.75 * sc, bar_col);

            if !sub.is_empty() {
                g.draw_text(
                    &sub,
                    x + 12.0 * sc,
                    y + 46.0 * sc,
                    bw,
                    18.0 * sc,
                    FontKind::Ui,
                    0,
                    10.5 * sc,
                    AlignX::Left,
                    false,
                    Color::hex(0x82849A, 1.0),
                );
            }
        }

        // Bottom Audio Output + Battery status footer
        let foot_y = area.y + area.h - 32.0 * sc;
        g.fill_round_rect(area.x, foot_y, area.w, 30.0 * sc, 10.0 * sc, Color::rgba(255, 255, 255, 0.06));
        g.draw_round_rect(area.x, foot_y, area.w, 30.0 * sc, 10.0 * sc, 1.0, Color::rgba(255, 255, 255, 0.10));
        draw_icon(
            g,
            if m.audio.muted { IconGlyph::Muted } else { IconGlyph::Speaker },
            area.x + 16.0 * sc,
            foot_y + 15.0 * sc,
            13.5 * sc,
            Color::hex(0x9EA0B4, 1.0),
        );
        let out_txt = format!("{}: {}", tr(lang, "output_device"), m.audio.device_name);
        g.draw_text(
            &out_txt,
            area.x + 28.0 * sc,
            foot_y,
            area.w - 140.0 * sc,
            30.0 * sc,
            FontKind::Ui,
            0,
            11.0 * sc,
            AlignX::Left,
            has_rtl(&out_txt),
            Color::hex(0xB8BACB, 1.0),
        );

        let pwr_txt = match m.sys.battery_pct {
            Some(pct) => format!("{}%{}", pct, if m.sys.battery_plugged { " ⚡" } else { "" }),
            None => "AC Power".into(),
        };
        g.draw_text(
            &pwr_txt,
            area.x + area.w - 104.0 * sc,
            foot_y,
            92.0 * sc,
            30.0 * sc,
            FontKind::Mono,
            1,
            10.8 * sc,
            AlignX::Right,
            false,
            if m.sys.battery_plugged {
                Color::hex(0x30D158, 1.0)
            } else {
                Color::hex(0xFF9F0A, 1.0)
            },
        );
    }

    fn render_alerts_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();
        let hdr = tr(lang, "notifications");
        g.draw_text(
            hdr,
            area.x,
            area.y,
            area.w,
            24.0 * sc,
            FontKind::Ui,
            2,
            12.0 * sc,
            AlignX::Left,
            has_rtl(hdr),
            Color::hex(0xEAEAF5, 1.0),
        );

        let mut list_top = area.y + 28.0 * sc;
        if m.notif_access == "Denied" {
            let perm_r = Rect::new(area.x, list_top, area.w, 28.0 * sc);
            let msg = tr(lang, "notif_denied");
            self.draw_pill_btn(
                g,
                perm_r,
                msg,
                has_rtl(msg),
                Color::hex(0xFF9500, 0.24),
                sc,
                UiAction::OpenNotifSettings,
            );
            list_top += 34.0 * sc;
        }

        let list_r = Rect::new(area.x, list_top, area.w, (area.y + area.h - list_top).max(40.0));
        if m.notifs.is_empty() {
            let empty = tr(lang, "no_notifs");
            g.draw_text(
                empty,
                list_r.x,
                list_r.y,
                list_r.w,
                list_r.h,
                FontKind::Ui,
                0,
                12.0 * sc,
                AlignX::Center,
                has_rtl(empty),
                Color::hex(0x7E8096, 1.0),
            );
            return;
        }

        let row_h = 46.0 * sc;
        let gap = 5.0 * sc;
        let total_h = (m.notifs.len() as f32) * (row_h + gap) - gap;
        let max_s = (total_h - list_r.h).max(0.0);
        let cur_s = self
            .scrolls
            .get(&ScrollZone::NotifList)
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, max_s);
        self.scrolls.insert(ScrollZone::NotifList, cur_s);

        g.push_clip_rect(list_r.x, list_r.y, list_r.w, list_r.h);
        let row_w = list_r.w - if max_s > 1.0 { 10.0 * sc } else { 0.0 };
        for (i, n) in m.notifs.iter().enumerate() {
            let ry = list_r.y + (i as f32) * (row_h + gap) - cur_s;
            if ry + row_h < list_r.y || ry > list_r.y + list_r.h {
                continue;
            }
            let rr = Rect::new(list_r.x, ry, row_w, row_h);
            g.fill_round_rect(rr.x, rr.y, rr.w, rr.h, 10.0 * sc, Color::rgba(255, 255, 255, 0.07));
            g.draw_round_rect(rr.x, rr.y, rr.w, rr.h, 10.0 * sc, 1.0, Color::rgba(255, 255, 255, 0.11));

            let head = if !n.title.is_empty() && n.title != n.app {
                format!("{} — {}", n.app, n.title)
            } else if !n.title.is_empty() {
                n.title.clone()
            } else {
                n.app.clone()
            };
            let rtl = has_rtl(&head) || has_rtl(&n.body);
            let tx = rr.x + 12.0 * sc;
            let tw = (rr.w - 44.0 * sc).max(40.0);
            if n.body.is_empty() {
                g.draw_text(
                    &head,
                    tx,
                    rr.y,
                    tw,
                    rr.h,
                    FontKind::Ui,
                    2,
                    11.5 * sc,
                    if rtl { AlignX::Right } else { AlignX::Left },
                    rtl,
                    Color::hex(0xF4F4FA, 1.0),
                );
            } else {
                g.draw_text(
                    &head,
                    tx,
                    rr.y + 5.0 * sc,
                    tw,
                    18.0 * sc,
                    FontKind::Ui,
                    2,
                    11.2 * sc,
                    if rtl { AlignX::Right } else { AlignX::Left },
                    rtl,
                    Color::hex(0xF4F4FA, 1.0),
                );
                g.draw_text(
                    &n.body,
                    tx,
                    rr.y + 23.0 * sc,
                    tw,
                    17.0 * sc,
                    FontKind::Ui,
                    0,
                    10.2 * sc,
                    if rtl { AlignX::Right } else { AlignX::Left },
                    rtl,
                    Color::hex(0xA4A6B8, 1.0),
                );
            }

            let dis_r = Rect::new(rr.x + rr.w - 28.0 * sc, rr.y + (rr.h - 22.0 * sc) * 0.5, 22.0 * sc, 22.0 * sc);
            if list_r.contains(self.cursor_x, self.cursor_y) && dis_r.contains(self.cursor_x, self.cursor_y) {
                g.fill_round_rect(dis_r.x, dis_r.y, dis_r.w, dis_r.h, 11.0 * sc, Color::rgba(255, 255, 255, 0.16));
            }
            draw_icon(g, IconGlyph::Close, dis_r.x + 11.0 * sc, dis_r.y + 11.0 * sc, 10.0 * sc, Color::hex(0xA4A6B8, 1.0));
            if list_r.contains(self.cursor_x, self.cursor_y) {
                self.hits.push(HitRegion {
                    rect: dis_r,
                    action: UiAction::NotifDismiss(n.id),
                    pointer: true,
                });
            }
        }
        g.pop_clip_rect();
        if max_s > 1.0 {
            self.draw_scrollbar(g, list_r, cur_s, max_s, sc);
        }
        self.scroll_zones.push(ScrollRegion {
            zone: ScrollZone::NotifList,
            rect: list_r,
            max_scroll: max_s,
        });
    }

    fn render_settings_tab(&mut self, g: &mut GpuEngine, m: &AppModel, area: Rect, sc: f32) {
        let lang = m.settings.language.as_str();

        // Top Row: Style Mode [Pill | Notch] + Theme [Adaptive | Glass | OLED] + Display + Language
        let mut sx = area.x;
        let top_h = 26.0 * sc;

        // Style selector
        let style_w = 112.0 * sc;
        g.fill_round_rect(sx, area.y, style_w, top_h, 13.0 * sc, Color::rgba(255, 255, 255, 0.08));
        g.draw_round_rect(sx, area.y, style_w, top_h, 13.0 * sc, 1.0, Color::rgba(255, 255, 255, 0.12));
        for (i, (mode, key)) in [("pill", "style_pill"), ("notch", "style_notch")].into_iter().enumerate() {
            let lbl = tr(lang, key);
            let r = Rect::new(sx + 3.0 * sc + (i as f32) * 53.0 * sc, area.y + 3.0 * sc, 53.0 * sc, 20.0 * sc);
            let act = m.settings.style_mode == mode;
            if act {
                g.fill_round_rect(r.x, r.y, r.w, r.h, 10.0 * sc, Color::hex(0x7C5CFF, 1.0));
            }
            g.draw_text(
                lbl,
                r.x,
                r.y,
                r.w,
                r.h,
                FontKind::Ui,
                1,
                10.8 * sc,
                AlignX::Center,
                has_rtl(lbl),
                if act { Color::rgba(255, 255, 255, 1.0) } else { Color::hex(0xA6A8BA, 1.0) },
            );
            self.hits.push(HitRegion {
                rect: r,
                action: UiAction::SetStyle(mode),
                pointer: true,
            });
        }
        sx += style_w + 8.0 * sc;

        // Theme selector: Adaptive | Glass | OLED
        let th_w = 186.0 * sc;
        g.fill_round_rect(sx, area.y, th_w, top_h, 13.0 * sc, Color::rgba(255, 255, 255, 0.08));
        g.draw_round_rect(sx, area.y, th_w, top_h, 13.0 * sc, 1.0, Color::rgba(255, 255, 255, 0.12));
        for (i, (preset, key)) in [
            ("adaptive", "theme_adaptive"),
            ("glass", "theme_glass"),
            ("obsidian", "theme_obsidian"),
        ]
        .into_iter()
        .enumerate()
        {
            let lbl = tr(lang, key);
            let r = Rect::new(sx + 3.0 * sc + (i as f32) * 60.0 * sc, area.y + 3.0 * sc, 60.0 * sc, 20.0 * sc);
            let act = m.settings.theme_preset == preset;
            if act {
                g.fill_round_rect(r.x, r.y, r.w, r.h, 10.0 * sc, self.accent.with_alpha(0.92));
            }
            g.draw_text(
                lbl,
                r.x,
                r.y,
                r.w,
                r.h,
                FontKind::Ui,
                1,
                10.2 * sc,
                AlignX::Center,
                has_rtl(lbl),
                if act { Color::rgba(255, 255, 255, 1.0) } else { Color::hex(0xA6A8BA, 1.0) },
            );
            self.hits.push(HitRegion {
                rect: r,
                action: UiAction::SetTheme(preset),
                pointer: true,
            });
        }

        // Right side: Language + Display switcher
        let lang_lbl = if lang == "en" { "فارسی" } else { "English" };
        let lang_r = Rect::new(area.x + area.w - 64.0 * sc, area.y, 64.0 * sc, top_h);
        self.draw_pill_btn(
            g,
            lang_r,
            lang_lbl,
            lang == "en",
            Color::rgba(255, 255, 255, 0.09),
            sc,
            UiAction::ToggleLang,
        );

        if m.monitor_count > 1 {
            let mon_lbl = format!("Display {}", m.settings.monitor_index + 1);
            let mon_r = Rect::new(lang_r.x - 78.0 * sc, area.y, 72.0 * sc, top_h);
            self.draw_pill_btn(
                g,
                mon_r,
                &mon_lbl,
                false,
                Color::rgba(255, 255, 255, 0.09),
                sc,
                UiAction::CycleMonitor,
            );
        }

        // Row 2: Sliders (Scale | Top Gap | Offset X)
        let srow_y = area.y + 34.0 * sc;
        let sl_col_w = (area.w - 24.0 * sc) / 3.0;
        let s_scale = self.slider_preview.get(&SliderKind::SettingScale).copied().unwrap_or((m.settings.ui_scale - 0.85) / 0.40);
        let s_gap = self.slider_preview.get(&SliderKind::SettingTopMargin).copied().unwrap_or((m.settings.top_margin as f32 - 2.0) / 26.0);
        let s_off = self.slider_preview.get(&SliderKind::SettingOffsetX).copied().unwrap_or((m.settings.horizontal_offset as f32 + 320.0) / 640.0);

        let sliders_meta = [
            (
                0,
                SliderKind::SettingScale,
                format!("{}: {}%", tr(lang, "scale"), ((0.85 + s_scale * 0.40) * 100.0).round() as i32),
                (m.settings.ui_scale - 0.85) / 0.40,
                true,
            ),
            (
                1,
                SliderKind::SettingTopMargin,
                format!("{}: {}px", tr(lang, "top_margin"), (2.0 + s_gap * 26.0).round() as i32),
                (m.settings.top_margin as f32 - 2.0) / 26.0,
                m.settings.style_mode != "notch",
            ),
            (
                2,
                SliderKind::SettingOffsetX,
                {
                    let off = (-320.0 + s_off * 640.0).round() as i32;
                    format!("{}: {}{}px", tr(lang, "h_offset"), if off >= 0 { "+" } else { "" }, off)
                },
                (m.settings.horizontal_offset as f32 + 320.0) / 640.0,
                true,
            ),
        ];

        for (i, kind, lbl, val, enabled) in sliders_meta {
            let cx = area.x + (i as f32) * (sl_col_w + 12.0 * sc);
            g.draw_text(
                &lbl,
                cx,
                srow_y,
                sl_col_w,
                16.0 * sc,
                FontKind::Ui,
                1,
                10.2 * sc,
                AlignX::Left,
                has_rtl(&lbl),
                Color::hex(0xB4B6C8, if enabled { 1.0 } else { 0.42 }),
            );
            let _ = self.draw_capsule_slider(
                g,
                kind,
                Rect::new(cx, srow_y + 16.0 * sc, sl_col_w, 18.0 * sc),
                val,
                Color::hex(0x7C5CFF, 1.0),
                4.5 * sc,
                7.0 * sc,
                enabled,
                sc,
            );
        }

        // Row 3: 2x5 Apple Pill Switches Grid
        let g_y = area.y + 74.0 * sc;
        let g_col_w = (area.w - 14.0 * sc) * 0.5;
        let g_row_h = ((area.y + area.h - g_y) / 5.0).clamp(24.0 * sc, 31.0 * sc);
        let switches: [(&'static str, &'static str, bool, Color); 10] = [
            ("auto_hide_fullscreen", "fullscreen_hide", m.settings.auto_hide_fullscreen, Color::hex(0x7C5CFF, 1.0)),
            ("show_volume_osd", "show_osd", m.settings.show_volume_osd, Color::hex(0x7C5CFF, 1.0)),
            ("show_notifications", "show_notifs", m.settings.show_notifications, Color::hex(0x7C5CFF, 1.0)),
            ("ambient_glow", "ambient_glow", m.settings.ambient_glow, Color::hex(0x7C5CFF, 1.0)),
            ("hover_controls", "hover_controls", m.settings.hover_controls, Color::hex(0x7C5CFF, 1.0)),
            ("hover_auto_expand", "hover_expand", m.settings.hover_auto_expand, Color::hex(0x7C5CFF, 1.0)),
            ("show_privacy_osd", "privacy_osd", m.settings.show_privacy_osd, Color::hex(0x7C5CFF, 1.0)),
            ("show_power_osd", "power_osd", m.settings.show_power_osd, Color::hex(0x7C5CFF, 1.0)),
            ("scroll_volume", "scroll_volume_lbl", m.settings.scroll_volume, Color::hex(0x7C5CFF, 1.0)),
            ("start_with_windows", "autostart", m.settings.start_with_windows, Color::hex(0x30D158, 1.0)),
        ];

        for (idx, (key, tr_key, checked, col)) in switches.into_iter().enumerate() {
            let c_idx = idx % 2;
            let r_idx = idx / 2;
            let rx = area.x + (c_idx as f32) * (g_col_w + 14.0 * sc);
            let ry = g_y + (r_idx as f32) * g_row_h;
            let lbl = if tr_key == "scroll_volume_lbl" {
                if lang == "fa" { "تغییر صدا با اسکرول" } else { "Scroll to Change Volume" }
            } else {
                tr(lang, tr_key)
            };
            self.draw_pill_switch(g, Rect::new(rx, ry, g_col_w, g_row_h), lbl, checked, col, key, sc);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill_btn(
        &mut self,
        g: &mut GpuEngine,
        r: Rect,
        lbl: &str,
        rtl: bool,
        base_bg: Color,
        sc: f32,
        action: UiAction,
    ) {
        let hov = r.contains(self.cursor_x, self.cursor_y);
        let bg = if hov {
            Color {
                a: (base_bg.a + 0.12).min(1.0),
                ..base_bg
            }
        } else {
            base_bg
        };
        g.fill_round_rect(r.x, r.y, r.w, r.h, r.h * 0.5, bg);
        g.draw_round_rect(r.x, r.y, r.w, r.h, r.h * 0.5, 1.0, Color::rgba(255, 255, 255, 0.16));
        g.draw_text(
            lbl,
            r.x + 6.0 * sc,
            r.y,
            (r.w - 12.0 * sc).max(8.0),
            r.h,
            FontKind::Ui,
            1,
            11.0 * sc,
            AlignX::Center,
            rtl,
            Color::rgba(255, 255, 255, 0.98),
        );
        self.hits.push(HitRegion {
            rect: r,
            action,
            pointer: true,
        });
    }

    fn draw_pill_switch(
        &mut self,
        g: &mut GpuEngine,
        r: Rect,
        lbl: &str,
        checked: bool,
        active_col: Color,
        setting_key: &'static str,
        sc: f32,
    ) {
        let hov = r.contains(self.cursor_x, self.cursor_y);
        let track_w = 34.0 * sc;
        let track_h = 19.0 * sc;
        let track_x = r.x + r.w - track_w;
        let track_y = r.y + (r.h - track_h) * 0.5;
        let rtl = has_rtl(lbl);

        g.draw_text(
            lbl,
            r.x,
            r.y,
            (r.w - track_w - 8.0 * sc).max(20.0),
            r.h,
            FontKind::Ui,
            if hov { 1 } else { 0 },
            11.0 * sc,
            if rtl { AlignX::Right } else { AlignX::Left },
            rtl,
            if hov { Color::hex(0xF6F6FC, 1.0) } else { Color::hex(0xD2D4E4, 1.0) },
        );

        g.fill_round_rect(
            track_x,
            track_y,
            track_w,
            track_h,
            track_h * 0.5,
            if checked {
                active_col
            } else {
                Color::rgba(255, 255, 255, 0.16)
            },
        );
        let knob_sz = 13.0 * sc;
        let knob_x = if checked {
            track_x + track_w - knob_sz - 3.0 * sc
        } else {
            track_x + 3.0 * sc
        };
        g.fill_round_rect(
            knob_x,
            track_y + (track_h - knob_sz) * 0.5,
            knob_sz,
            knob_sz,
            knob_sz * 0.5,
            Color::rgba(255, 255, 255, 1.0),
        );
        self.hits.push(HitRegion {
            rect: r,
            action: UiAction::ToggleSetting(setting_key),
            pointer: true,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_capsule_slider(
        &mut self,
        g: &mut GpuEngine,
        kind: SliderKind,
        r: Rect,
        value: f32,
        fill_col: Color,
        base_h: f32,
        active_h: f32,
        enabled: bool,
        sc: f32,
    ) -> f32 {
        let dragging = self.active_slider.as_ref() == Some(&kind);
        let hov = enabled && r.contains(self.cursor_x, self.cursor_y);
        let shown = if dragging {
            self.slider_preview
                .get(&kind)
                .copied()
                .unwrap_or(value)
                .clamp(0.0, 1.0)
        } else {
            value.clamp(0.0, 1.0)
        };
        let th = if dragging || hov { active_h } else { base_h };
        let ty = r.y + (r.h - th) * 0.5;
        let op = if enabled { 1.0 } else { 0.42 };

        g.fill_round_rect(
            r.x,
            ty,
            r.w,
            th,
            th * 0.5,
            Color::rgba(255, 255, 255, 0.16 * op),
        );
        let fw = r.w * shown;
        if fw > 1.0 {
            g.fill_round_rect(
                r.x,
                ty,
                fw,
                th,
                th * 0.5,
                fill_col.with_alpha(fill_col.a * op),
            );
        }
        if dragging || hov {
            let thumb_d = th + 5.0 * sc;
            let tx = (r.x + fw - thumb_d * 0.5).clamp(r.x, r.x + r.w - thumb_d);
            g.fill_round_rect(
                tx,
                r.y + (r.h - thumb_d) * 0.5,
                thumb_d,
                thumb_d,
                thumb_d * 0.5,
                Color::rgba(255, 255, 255, 1.0),
            );
        }
        self.sliders.push(SliderRegion {
            id: kind,
            rect: r,
            enabled,
        });
        shown
    }

    fn draw_scrollbar(&self, g: &mut GpuEngine, list_r: Rect, scroll: f32, max_scroll: f32, sc: f32) {
        let ratio_vis = (list_r.h / (list_r.h + max_scroll)).clamp(0.18, 1.0);
        let sb_h = list_r.h * ratio_vis;
        let frac = if max_scroll > 0.0 {
            scroll / max_scroll
        } else {
            0.0
        };
        let sb_y = list_r.y + (list_r.h - sb_h) * frac;
        g.fill_round_rect(
            list_r.x + list_r.w - 4.0 * sc,
            sb_y,
            4.0 * sc,
            sb_h,
            2.0 * sc,
            Color::rgba(255, 255, 255, 0.28),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_marquee_text(
        &mut self,
        g: &mut GpuEngine,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        bold: u8,
        color: Color,
        animate: bool,
        is_compact: bool,
    ) {
        if text.is_empty() || w <= 2.0 {
            return;
        }
        let rtl = has_rtl(text);
        let tw = g.measure_text(text, FontKind::Ui, bold, size, rtl);
        if tw <= w + 2.0 || rtl {
            g.draw_text(
                text,
                x,
                y,
                w,
                h,
                FontKind::Ui,
                bold,
                size,
                if rtl { AlignX::Right } else { AlignX::Left },
                rtl,
                color,
            );
            return;
        }

        let gap = 36.0;
        let cycle = tw + gap;
        let (sx, pt) = if is_compact {
            (&mut self.compact_scroll_x, &mut self.compact_pause_t)
        } else {
            (&mut self.media_scroll_x, &mut self.media_pause_t)
        };
        if animate {
            if *pt > 0.0 {
                *pt = (*pt - 0.016).max(0.0);
            } else {
                *sx += 0.42;
                if *sx >= cycle {
                    *sx = 0.0;
                    *pt = 1.4;
                }
            }
        } else {
            *sx = 0.0;
        }
        let cur_sx = *sx;
        let _ = D2D_RECT_F::default();
        g.push_clip_rect(x, y, w, h);
        g.draw_text(text, x - cur_sx, y, tw + 8.0, h, FontKind::Ui, bold, size, AlignX::Left, false, color);
        g.draw_text(text, x + cycle - cur_sx, y, tw + 8.0, h, FontKind::Ui, bold, size, AlignX::Left, false, color);
        g.pop_clip_rect();
    }
}

fn in_rounded_rect(px: f32, py: f32, r: Rect, rad: f32) -> bool {
    if !r.contains(px, py) {
        return false;
    }
    let rad = rad.min(r.w * 0.5).min(r.h * 0.5);
    if rad <= 1.0 {
        return true;
    }
    if (px >= r.x + rad && px <= r.x + r.w - rad) || (py >= r.y + rad && py <= r.y + r.h - rad) {
        return true;
    }
    let cx = if px < r.x + rad { r.x + rad } else { r.x + r.w - rad };
    let cy = if py < r.y + rad { r.y + rad } else { r.y + r.h - rad };
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= rad * rad
}
