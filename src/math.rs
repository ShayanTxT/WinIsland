//! Spring physics solver, color math, RTL detection, expression evaluator, and formatting.

use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping_ratio: f32) -> Self {
        let damping = 2.0 * damping_ratio * stiffness.sqrt();
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
        }
    }

    pub fn set_immediate(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.001, 0.05);
        // 2-step semi-implicit Euler for unconditionally crisp Apple-like spring curves
        let steps = 2;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let accel = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        if (self.target - self.value).abs() < 0.08 && self.velocity.abs() < 0.35 {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub const fn hex(rgb: u32, a: f32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a: a.clamp(0.0, 1.0), ..self }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    pub fn tint(self, accent: Self, weight: f32) -> Self {
        let w = weight.clamp(0.0, 1.0);
        Self {
            r: self.r * (1.0 - w) + accent.r * w,
            g: self.g * (1.0 - w) + accent.g * w,
            b: self.b * (1.0 - w) + accent.b * w,
            a: self.a,
        }
    }
}

pub fn hsv_to_color(h: f32, s: f32, v: f32, a: f32) -> Color {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color { r, g, b, a }
}

pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let s = if mx > 1e-4 { d / mx } else { 0.0 };
    let h = if d < 1e-4 {
        0.0
    } else if (mx - r).abs() < 1e-4 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (mx - g).abs() < 1e-4 {
        (((b - r) / d) + 2.0) / 6.0
    } else {
        (((r - g) / d) + 4.0) / 6.0
    };
    (h, s, mx)
}

/// Extract vibrant album accent color from decoded BGRA8 pixel buffer.
pub fn extract_accent_from_bgra(bgra: &[u8], w: u32, h: u32, fallback_app: &str) -> Color {
    if w > 0 && h > 0 && bgra.len() >= (w * h * 4) as usize {
        let mut best_score = -1.0_f32;
        let mut best_rgb = (124u8, 92u8, 255u8);
        let step_x = (w / 24).max(1);
        let step_y = (h / 24).max(1);
        for y in (0..h).step_by(step_y as usize) {
            for x in (0..w).step_by(step_x as usize) {
                let idx = ((y * w + x) * 4) as usize;
                let b = bgra[idx];
                let g = bgra[idx + 1];
                let r = bgra[idx + 2];
                let mx = r.max(g).max(b) as f32;
                let mn = r.min(g).min(b) as f32;
                let sat = (mx - mn) / 255.0;
                let lum = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0;
                if !(0.14..=0.92).contains(&lum) {
                    continue;
                }
                let score = sat * 2.2 + (1.0 - (lum - 0.55).abs()) * 0.6;
                if score > best_score {
                    best_score = score;
                    best_rgb = (r, g, b);
                }
            }
        }
        if best_score > 0.12 {
            let (hue, sat, val) = rgb_to_hsv(
                best_rgb.0 as f32 / 255.0,
                best_rgb.1 as f32 / 255.0,
                best_rgb.2 as f32 / 255.0,
            );
            return hsv_to_color(hue, sat.max(0.38), val.clamp(0.70, 0.96), 1.0);
        }
    }
    app_accent_fallback(fallback_app)
}

pub fn app_accent_fallback(app_name: &str) -> Color {
    match app_name {
        "Spotify" => Color::hex(0x1DB954, 1.0),
        "Chrome" => Color::hex(0xFF453A, 1.0),
        "Edge" => Color::hex(0x38BDF8, 1.0),
        "Brave" => Color::hex(0xFB923C, 1.0),
        "Firefox" => Color::hex(0xFF7139, 1.0),
        "Telegram" => Color::hex(0x38BDF8, 1.0),
        "Media Player" => Color::hex(0xA855F7, 1.0),
        "VLC" | "vlc" => Color::hex(0xF97316, 1.0),
        "Apple Music" => Color::hex(0xFA2D48, 1.0),
        _ => Color::hex(0x7C5CFF, 1.0),
    }
}

pub fn has_rtl(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{0590}'..='\u{08FF}').contains(&c) || ('\u{FB50}'..='\u{FEFF}').contains(&c))
}

pub fn fmt_mm_ss(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let ss = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{ss:02}")
    } else {
        format!("{m}:{ss:02}")
    }
}

pub fn fmt_timer_mm_ss(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let ss = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{ss:02}")
    } else {
        format!("{m:02}:{ss:02}")
    }
}

pub fn fmt_net(kbps: f64) -> String {
    if kbps >= 1024.0 {
        format!("{:.1} MB/s", kbps / 1024.0)
    } else {
        format!("{:.0} KB/s", kbps)
    }
}

pub fn fmt_size(p: &Path) -> String {
    let Ok(meta) = std::fs::metadata(p) else {
        return "File".into();
    };
    if meta.is_dir() {
        return "Folder".into();
    }
    let mut b = meta.len() as f64;
    for u in ["B", "KB", "MB", "GB"] {
        if b < 1024.0 || u == "GB" {
            return if u == "B" {
                format!("{b:.0} B")
            } else {
                format!("{b:.1} {u}")
            };
        }
        b /= 1024.0;
    }
    "File".into()
}

/// Safe recursive-descent math expression evaluator for `= expr`.
pub fn eval_math(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.starts_with('=') {
        return String::new();
    }
    let expr = trimmed[1..]
        .trim()
        .replace('×', "*")
        .replace('÷', "/")
        .replace('−', "-")
        .replace("**", "^");
    if expr.is_empty() || expr.len() > 80 {
        return String::new();
    }
    let bytes: Vec<char> = expr.chars().collect();
    let mut pos = 0usize;
    let Some(val) = parse_expr(&bytes, &mut pos) else {
        return String::new();
    };
    skip_spaces(&bytes, &mut pos);
    if pos != bytes.len() || !val.is_finite() {
        return String::new();
    }
    if (val - val.round()).abs() < 1e-9 && val.abs() < 9e15 {
        format!("= {}", format_commas(val.round() as i64))
    } else {
        let s = format!("{val:.4}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        format!("= {trimmed}")
    }
}

fn format_commas(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + 6);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let rev: String = out.chars().rev().collect();
    if neg { format!("-{rev}") } else { rev }
}

fn skip_spaces(c: &[char], p: &mut usize) {
    while *p < c.len() && c[*p].is_whitespace() {
        *p += 1;
    }
}

fn parse_expr(c: &[char], p: &mut usize) -> Option<f64> {
    let mut v = parse_term(c, p)?;
    loop {
        skip_spaces(c, p);
        if *p >= c.len() {
            break;
        }
        match c[*p] {
            '+' => {
                *p += 1;
                v += parse_term(c, p)?;
            }
            '-' => {
                *p += 1;
                v -= parse_term(c, p)?;
            }
            _ => break,
        }
    }
    Some(v)
}

fn parse_term(c: &[char], p: &mut usize) -> Option<f64> {
    let mut v = parse_power(c, p)?;
    loop {
        skip_spaces(c, p);
        if *p >= c.len() {
            break;
        }
        match c[*p] {
            '*' => {
                *p += 1;
                v *= parse_power(c, p)?;
            }
            '/' => {
                *p += 1;
                let rhs = parse_power(c, p)?;
                if rhs.abs() < 1e-15 {
                    return None;
                }
                v /= rhs;
            }
            '%' => {
                *p += 1;
                let rhs = parse_power(c, p)?;
                if rhs.abs() < 1e-15 {
                    return None;
                }
                v %= rhs;
            }
            _ => break,
        }
    }
    Some(v)
}

fn parse_power(c: &[char], p: &mut usize) -> Option<f64> {
    let base = parse_unary(c, p)?;
    skip_spaces(c, p);
    if *p < c.len() && c[*p] == '^' {
        *p += 1;
        let exp = parse_power(c, p)?;
        Some(base.powf(exp))
    } else {
        Some(base)
    }
}

fn parse_unary(c: &[char], p: &mut usize) -> Option<f64> {
    skip_spaces(c, p);
    if *p >= c.len() {
        return None;
    }
    match c[*p] {
        '+' => {
            *p += 1;
            parse_unary(c, p)
        }
        '-' => {
            *p += 1;
            Some(-parse_unary(c, p)?)
        }
        _ => parse_primary(c, p),
    }
}

fn parse_primary(c: &[char], p: &mut usize) -> Option<f64> {
    skip_spaces(c, p);
    if *p >= c.len() {
        return None;
    }
    if c[*p] == '(' {
        *p += 1;
        let v = parse_expr(c, p)?;
        skip_spaces(c, p);
        if *p < c.len() && c[*p] == ')' {
            *p += 1;
            return Some(v);
        }
        return None;
    }
    // Optional sqrt(...) function
    if c[*p].is_ascii_alphabetic() {
        let start = *p;
        while *p < c.len() && c[*p].is_ascii_alphabetic() {
            *p += 1;
        }
        let ident: String = c[start..*p].iter().collect();
        if ident.eq_ignore_ascii_case("pi") {
            return Some(std::f64::consts::PI);
        }
        skip_spaces(c, p);
        if *p < c.len() && c[*p] == '(' {
            *p += 1;
            let arg = parse_expr(c, p)?;
            skip_spaces(c, p);
            if *p >= c.len() || c[*p] != ')' {
                return None;
            }
            *p += 1;
            return match ident.to_ascii_lowercase().as_str() {
                "sqrt" if arg >= 0.0 => Some(arg.sqrt()),
                "abs" => Some(arg.abs()),
                _ => None,
            };
        }
        return None;
    }

    let start = *p;
    let mut seen_dot = false;
    while *p < c.len() && (c[*p].is_ascii_digit() || (c[*p] == '.' && !seen_dot) || c[*p] == '_')
    {
        if c[*p] == '.' {
            seen_dot = true;
        }
        *p += 1;
    }
    if *p == start {
        return None;
    }
    let num_s: String = c[start..*p].iter().filter(|&&ch| ch != '_').collect();
    num_s.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_eval_math_and_spring() {
        assert_eq!(eval_math("= 125 * 4.5"), "= 562.5");
        assert_eq!(eval_math("= (10 + 5) * 2^3"), "= 120");
        assert_eq!(eval_math("= sqrt(144)"), "= 12");
        assert_eq!(eval_math("hello note"), "");
        assert_eq!(eval_math("= 1/0"), "");

        let mut sp = Spring::new(0.0, 320.0, 0.72);
        sp.target = 100.0;
        for _ in 0..80 {
            sp.step(0.016);
        }
        assert!((sp.value - 100.0).abs() < 0.2);
    }

    #[test]
    fn test_rtl_detection() {
        assert!(has_rtl("سلام دنیا"));
        assert!(!has_rtl("Blinding Lights 2026"));
    }
}
