//! Mesin Animasi Transisi Tema **Mengelupas (*Peel Reveal*) 60 FPS** berbasis GPU `Mesh`.
//!
//! Cara kerja:
//! 1. Saat tombol tema (Gelap ↔ Terang) diklik, layar tema lama ditangkap ke tekstur GPU.
//! 2. Aplikasi langsung beralih ke tema baru yang tajam di bawahnya.
//! 3. Lapisan gambar tema lama kemudian "mengelupas" mulus dari titik tombol tema menyapu
//!    seluruh layar selama ~0,72 detik dengan kurva *ease-in-out* solid, bayangan lipatan lembut,
//!    dan kilau tepi halus — tanpa dependensi tambahan.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Vec2,
    epaint::Mesh,
};

use crate::core::recent::ThemeMode;
use crate::ui::theme;

/// Durasi transisi mengelupas dalam detik (solid, halus, tidak terlalu cepat).
const TRANSITION_DURATION_SECS: f64 = 0.72;
/// Batas tunggu maksimal tangkapan layar GPU sebelum memakai fallback aman.
const SCREENSHOT_TIMEOUT_SECS: f64 = 0.22;
/// Jumlah segmen lingkaran untuk tepi kelupasan yang benar-benar mulus.
const RING_SEGMENTS: usize = 128;

enum TransitionPhase {
    Idle,
    /// Menunggu tangkapan frame tema lama dari framebuffer GPU.
    WaitingScreenshot {
        origin: Pos2,
        target_mode: ThemeMode,
        requested_at: f64,
        rx: Receiver<Arc<ColorImage>>,
    },
    /// Sedang mengelupas tekstur tema lama (`old_tex`) dari `origin` menyapu seluruh jendela.
    Peeling {
        origin: Pos2,
        target_mode: ThemeMode,
        old_tex: TextureHandle,
        start_time: f64,
    },
    /// Fallback halus apabila driver tidak mengembalikan screenshot.
    FallbackWave {
        origin: Pos2,
        from_color: Color32,
        start_time: f64,
    },
}

/// Pengelola animasi transisi tema Gelap ↔ Terang.
pub struct ThemeTransition {
    phase: TransitionPhase,
}

impl Default for ThemeTransition {
    fn default() -> Self {
        Self {
            phase: TransitionPhase::Idle,
        }
    }
}

impl ThemeTransition {
    /// Memulai transisi tema mengelupas yang memancar dari posisi layar `origin` (tombol tema).
    pub fn start(&mut self, ctx: &egui::Context, origin: Pos2, target_mode: ThemeMode) {
        if target_mode == theme::current_theme_mode() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let (tx, rx) = mpsc::channel();
        let ctx_wake = ctx.clone();
        self.phase = TransitionPhase::WaitingScreenshot {
            origin,
            target_mode,
            requested_at: now,
            rx,
        };
        ctx.request_screenshot(move |img| {
            let _ = tx.send(img);
            ctx_wake.request_repaint();
        });
        ctx.request_repaint();
    }

    /// Apakah sedang ada transisi aktif.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !matches!(self.phase, TransitionPhase::Idle)
    }

    /// Dipanggil di AWAL frame `update`: menerima tangkapan layar lama, langsung menerapkan
    /// tema baru ke `egui::Context`, dan mengembalikan `Some(target_mode)` saat tema baru aktif.
    pub fn poll_and_apply(&mut self, ctx: &egui::Context) -> Option<ThemeMode> {
        let (origin, target_mode, requested_at, captured) = match &self.phase {
            TransitionPhase::WaitingScreenshot {
                origin,
                target_mode,
                requested_at,
                rx,
            } => (*origin, *target_mode, *requested_at, rx.try_recv().ok()),
            _ => return None,
        };

        let now = ctx.input(|i| i.time);

        if let Some(color_image) = captured {
            let old_tex = ctx.load_texture(
                "theme_peel_snapshot",
                (*color_image).clone(),
                TextureOptions::LINEAR,
            );
            theme::apply_studio_theme(ctx, target_mode);
            self.phase = TransitionPhase::Peeling {
                origin,
                target_mode,
                old_tex,
                start_time: now,
            };
            ctx.request_repaint();
            return Some(target_mode);
        }

        if now - requested_at >= SCREENSHOT_TIMEOUT_SECS {
            let from_color = theme::bg_chrome();
            theme::apply_studio_theme(ctx, target_mode);
            self.phase = TransitionPhase::FallbackWave {
                origin,
                from_color,
                start_time: now,
            };
            ctx.request_repaint();
            return Some(target_mode);
        }

        ctx.request_repaint();
        None
    }

    /// Dipanggil di AKHIR frame `update` untuk menggambar lapisan tema lama yang mengelupas
    /// mulus di atas tema baru (pada lapisan `Order::Tooltip`).
    pub fn paint_overlay(&mut self, ctx: &egui::Context) {
        let screen_rect = ctx.content_rect();
        let now = ctx.input(|i| i.time);

        match &self.phase {
            TransitionPhase::Idle | TransitionPhase::WaitingScreenshot { .. } => {}
            TransitionPhase::Peeling {
                origin,
                target_mode,
                old_tex,
                start_time,
            } => {
                let raw_t = ((now - *start_time) / TRANSITION_DURATION_SECS).clamp(0.0, 1.0) as f32;
                if raw_t >= 1.0 {
                    self.phase = TransitionPhase::Idle;
                    return;
                }

                let eased = ease_in_out_cubic(raw_t);
                let max_r = max_corner_distance(*origin, screen_rect) + 28.0;
                let current_r = (max_r * eased).max(0.5);
                let outer_r = max_r + 64.0;

                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::unique("theme_peel_overlay_layer"),
                ));
                let clipped = painter.with_clip_rect(screen_rect);

                // 1) Gambar tekstur tema lama 1:1 di LUAR lingkaran radius `current_r`
                let mesh = build_peel_annulus_mesh(
                    old_tex.id(),
                    *origin,
                    current_r,
                    outer_r,
                    screen_rect,
                    RING_SEGMENTS,
                );
                clipped.add(egui::Shape::mesh(mesh));

                // 2) Gambar efek kelupasan 3D di sepanjang tepi lingkaran `current_r`:
                //    - Bayangan lembut jatuh ke tema baru di sisi dalam kelupasan
                //    - Tepi lipatan tajam + kilau cahaya lembut (curl highlight)
                let edge_fade = (1.0 - ((raw_t - 0.82).max(0.0) / 0.18)).clamp(0.0, 1.0);
                draw_peel_rim(&clipped, *origin, current_r, *target_mode, edge_fade);

                ctx.request_repaint();
            }
            TransitionPhase::FallbackWave {
                origin,
                from_color,
                start_time,
            } => {
                let raw_t = ((now - *start_time) / TRANSITION_DURATION_SECS).clamp(0.0, 1.0) as f32;
                if raw_t >= 1.0 {
                    self.phase = TransitionPhase::Idle;
                    return;
                }
                let eased = ease_in_out_cubic(raw_t);
                let max_r = max_corner_distance(*origin, screen_rect) + 28.0;
                let current_r = (max_r * eased).max(0.5);
                let alpha = ((1.0 - eased) * 180.0).round().clamp(0.0, 255.0) as u8;
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::unique("theme_peel_fallback_layer"),
                ));
                painter.circle_stroke(
                    *origin,
                    current_r,
                    Stroke::new(
                        24.0,
                        Color32::from_rgba_unmultiplied(
                            from_color.r(),
                            from_color.g(),
                            from_color.b(),
                            alpha,
                        ),
                    ),
                );
                ctx.request_repaint();
            }
        }
    }
}

/// Kurva *Cubic Ease-In-Out* yang solid, mulus, dan enak dilihat saat transisi tema.
#[must_use]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

/// Menghitung jarak terjauh dari titik asal `origin` ke keempat sudut persegi layar `rect`.
#[must_use]
pub fn max_corner_distance(origin: Pos2, rect: Rect) -> f32 {
    [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ]
    .into_iter()
    .map(|corner| origin.distance(corner))
    .fold(0.0_f32, f32::max)
}

/// Membangun GPU `Mesh` berbentuk cincin luar (`inner_r..outer_r`) dengan pemetaan UV 1:1
/// terhadap koordinat layar `screen_rect`, sehingga seluruh piksel tema lama di luar
/// lingkaran kelupasan tampil tajam sempurna tanpa distorsi.
fn build_peel_annulus_mesh(
    tex_id: egui::TextureId,
    origin: Pos2,
    inner_r: f32,
    outer_r: f32,
    screen_rect: Rect,
    segments: usize,
) -> Mesh {
    let mut mesh = Mesh::with_texture(tex_id);
    let sw = screen_rect.width().max(1.0);
    let sh = screen_rect.height().max(1.0);

    let to_uv = |pos: Pos2| -> Pos2 {
        Pos2::new(
            (pos.x - screen_rect.min.x) / sw,
            (pos.y - screen_rect.min.y) / sh,
        )
    };

    mesh.vertices.reserve((segments + 1) * 2);
    mesh.indices.reserve(segments * 6);

    for i in 0..=segments {
        let angle = (i as f32 / segments as f32) * TAU;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let p_in = origin + dir * inner_r;
        let p_out = origin + dir * outer_r;

        mesh.vertices.push(egui::epaint::Vertex {
            pos: p_in,
            uv: to_uv(p_in),
            color: Color32::WHITE,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p_out,
            uv: to_uv(p_out),
            color: Color32::WHITE,
        });
    }

    for i in 0..segments {
        let base = (i * 2) as u32;
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 3, base, base + 3, base + 2]);
    }

    mesh
}

/// Menggambar bayangan kelupasan lembut & kilau lipatan di tepi lingkaran `radius`.
fn draw_peel_rim(
    painter: &egui::Painter,
    origin: Pos2,
    radius: f32,
    target_mode: ThemeMode,
    fade: f32,
) {
    if fade <= 0.01 || radius <= 2.0 {
        return;
    }

    // 1. Bayangan lembut jatuh ke sisi tema baru (di dalam tepi kelupasan)
    let shadow_layers: [(f32, f32, f32); 3] =
        [(3.0, 5.0, 52.0), (9.0, 8.0, 28.0), (17.0, 10.0, 12.0)];
    for (inset, width, base_alpha) in shadow_layers {
        let r = radius - inset;
        if r > 2.0 {
            let a = (base_alpha * fade).round().clamp(0.0, 255.0) as u8;
            painter.circle_stroke(origin, r, Stroke::new(width, Color32::from_black_alpha(a)));
        }
    }

    // 2. Kilau tepi kelupasan lembut di sisi luar (efek lembar terkelupas ala aplikasi Shenzhen)
    let (rim_r, rim_g, rim_b) = match target_mode {
        ThemeMode::Light => (255_u8, 220_u8, 145_u8), // Kilau hangat matahari saat menuju Terang
        ThemeMode::Dark => (150_u8, 195_u8, 255_u8),  // Kilau dingin bulan saat menuju Gelap
    };

    let glow_a = (68.0 * fade).round().clamp(0.0, 255.0) as u8;
    painter.circle_stroke(
        origin,
        radius + 4.0,
        Stroke::new(
            7.0,
            Color32::from_rgba_unmultiplied(rim_r, rim_g, rim_b, glow_a),
        ),
    );

    let crisp_a = (195.0 * fade).round().clamp(0.0, 255.0) as u8;
    painter.circle_stroke(
        origin,
        radius + 0.5,
        Stroke::new(
            1.6,
            Color32::from_rgba_unmultiplied(rim_r, rim_g, rim_b, crisp_a),
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kurva_ease_in_out_cubic_mulus_dan_monoton() {
        assert!((ease_in_out_cubic(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_in_out_cubic(0.5) - 0.5).abs() < 1e-6);
        assert!((ease_in_out_cubic(1.0) - 1.0).abs() < 1e-6);

        let mut prev = -1.0_f32;
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            let v = ease_in_out_cubic(t);
            assert!(v >= prev);
            prev = v;
        }
    }

    #[test]
    fn jarak_sudut_terjauh_mencakup_seluruh_layar() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let top_right = Pos2::new(1260.0, 40.0);
        let max_d = max_corner_distance(top_right, rect);
        // Sudut terjauh adalah kiri-bawah (0, 720)
        let expected = top_right.distance(Pos2::new(0.0, 720.0));
        assert!((max_d - expected).abs() < 1e-3);
    }
}
