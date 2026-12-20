//! Picture comparison: side by side, difference map and blended overlay.

use crate::util;
use crate::{Cmd, Info};
use eframe::egui::{self, Color32, ColorImage, Key, Panel, TextEdit, TextureHandle, TextureOptions, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Side,
    Difference,
    Overlay,
}

pub struct ImageTab {
    pub left_path: String,
    pub right_path: String,
    left: Option<image::RgbaImage>,
    right: Option<image::RgbaImage>,
    tex_l: Option<TextureHandle>,
    tex_r: Option<TextureHandle>,
    tex_d: Option<TextureHandle>,
    mode: Mode,
    tolerance: u8,
    blend: f32,
    zoom: f32,
    fit: bool,
    diff_pixels: usize,
    total_pixels: usize,
    dirty: bool,
    status: String,
    pending: Vec<Cmd>,
}

fn load(path: &str) -> Result<Option<image::RgbaImage>, String> {
    if path.is_empty() {
        return Ok(None);
    }
    image::open(path).map(|i| Some(i.to_rgba8())).map_err(|e| format!("{path}: {e}"))
}

fn to_color(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

impl ImageTab {
    pub fn new(left: &str, right: &str) -> Self {
        let mut t = Self::empty(left, right);
        t.reload();
        t
    }

    fn empty(left: &str, right: &str) -> Self {
        Self {
            left_path: left.into(),
            right_path: right.into(),
            left: None,
            right: None,
            tex_l: None,
            tex_r: None,
            tex_d: None,
            mode: Mode::Side,
            tolerance: 3,
            blend: 0.5,
            zoom: 1.0,
            fit: true,
            diff_pixels: 0,
            total_pixels: 0,
            dirty: true,
            status: String::new(),
            pending: Vec::new(),
        }
    }

    pub fn from_images(l: image::RgbaImage, r: image::RgbaImage) -> Self {
        let mut t = Self::empty("", "");
        t.left = Some(l);
        t.right = Some(r);
        t.dirty = true;
        t
    }

    pub fn title(&self) -> String {
        let n = |p: &str, d: &str| if p.is_empty() { d.to_string() } else { util::file_name(p) };
        format!("{} ↔ {} (picture)", n(&self.left_path, "Left"), n(&self.right_path, "Right"))
    }

    fn reload(&mut self) {
        self.status.clear();
        match load(&self.left_path) {
            Ok(i) => self.left = i,
            Err(e) => self.status = e,
        }
        match load(&self.right_path) {
            Ok(i) => self.right = i,
            Err(e) => self.status = e,
        }
        self.dirty = true;
    }

    fn rebuild(&mut self, ctx: &egui::Context) {
        let opts = TextureOptions::NEAREST;
        self.tex_l = self.left.as_ref().map(|i| ctx.load_texture("img_l", to_color(i), opts));
        self.tex_r = self.right.as_ref().map(|i| ctx.load_texture("img_r", to_color(i), opts));
        self.tex_d = None;
        self.diff_pixels = 0;
        self.total_pixels = 0;
        if let (Some(l), Some(r)) = (&self.left, &self.right) {
            let w = l.width().max(r.width());
            let h = l.height().max(r.height());
            let mut px = Vec::with_capacity((w * h) as usize);
            // Tolerance is shown in percent (0-100).
            let tol = (self.tolerance as i32 * 255 + 50) / 100;
            for y in 0..h {
                for x in 0..w {
                    let a = (x < l.width() && y < l.height()).then(|| l.get_pixel(x, y).0);
                    let b = (x < r.width() && y < r.height()).then(|| r.get_pixel(x, y).0);
                    let c = match (a, b) {
                        (Some(a), Some(b)) => {
                            let d = (0..4).map(|k| (a[k] as i32 - b[k] as i32).abs()).max().unwrap_or(0);
                            if d > tol {
                                self.diff_pixels += 1;
                                Color32::from_rgb(230, 50, 70)
                            } else {
                                let g = ((a[0] as u32 * 30 + a[1] as u32 * 59 + a[2] as u32 * 11) / 100) as u8;
                                Color32::from_gray(g / 3 + 40)
                            }
                        }
                        _ => {
                            self.diff_pixels += 1;
                            Color32::from_rgb(230, 50, 200)
                        }
                    };
                    px.push(c);
                }
            }
            self.total_pixels = (w * h) as usize;
            self.tex_d = Some(ctx.load_texture(
                "img_d",
                ColorImage::new([w as usize, h as usize], px),
                opts,
            ));
        }
        self.dirty = false;
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    fn difference(&self) -> String {
        match (self.total_pixels, self.diff_pixels) {
            (0, _) => "Load two pictures to compare them".into(),
            (_, 0) => "Pictures match".into(),
            (all, n) => format!("{n} pixels differ ({:.2}%)", n as f64 * 100.0 / all as f64),
        }
    }

    pub fn info(&self) -> Info {
        let name = |p: &str| if p.is_empty() { "Not chosen".to_string() } else { p.to_string() };
        let dim = |i: &Option<image::RgbaImage>| i.as_ref().map(|i| format!("{}×{}", i.width(), i.height())).unwrap_or_else(|| "none".into());
        vec![
            ("Left picture", name(&self.left_path)),
            ("Right picture", name(&self.right_path)),
            ("Dimensions", format!("{} left, {} right", dim(&self.left), dim(&self.right))),
            ("Tolerance", format!("{} %", self.tolerance)),
            ("Result", self.difference()),
        ]
    }

    pub fn status_line(&self) -> String {
        if self.status.is_empty() { self.difference() } else { self.status.clone() }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Reload => reload = true,
                Cmd::Swap => {
                    std::mem::swap(&mut self.left_path, &mut self.right_path);
                    std::mem::swap(&mut self.left, &mut self.right);
                    self.dirty = true;
                }
                _ => {}
            }
        }
        if self.dirty {
            self.rebuild(&ui.ctx().clone());
        }
        let mut rebuild = false;
        Panel::top(ui.scope_id().with("img_top")).show(ui, |ui| {
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                for (idx, col) in cols.iter_mut().enumerate() {
                    col.horizontal(|ui| {
                        let w = (ui.available_width() - 80.0).max(60.0);
                        let path = if idx == 1 { &mut self.right_path } else { &mut self.left_path };
                        let resp = ui.add(TextEdit::singleline(path).desired_width(w).hint_text("Image path"));
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            reload = true;
                        }
                        if ui.button("Browse…").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "gif"])
                                .pick_file()
                            {
                                *path = p.to_string_lossy().into_owned();
                                reload = true;
                            }
                        }
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.mode, Mode::Side, "Side by side");
                ui.selectable_value(&mut self.mode, Mode::Difference, "Difference");
                ui.selectable_value(&mut self.mode, Mode::Overlay, "Ghost overlay");
                ui.separator();
                let r = ui.add(egui::Slider::new(&mut self.tolerance, 0..=100).suffix(" %").text("Tolerance"));
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    rebuild = true;
                }
                if self.mode == Mode::Overlay {
                    ui.add(egui::Slider::new(&mut self.blend, 0.0..=1.0).text("Blend"));
                }
                ui.separator();
                ui.checkbox(&mut self.fit, "Fit to window");
                if !self.fit {
                    ui.add(egui::Slider::new(&mut self.zoom, 0.1..=8.0).logarithmic(true).text("Zoom"));
                }
                if ui.button("Reload").clicked() {
                    reload = true;
                }
            });
            ui.add_space(2.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let avail = ui.available_size();
            let (lw, lh) = self.left.as_ref().map(|i| (i.width(), i.height())).unwrap_or((1, 1));
            let (rw, rh) = self.right.as_ref().map(|i| (i.width(), i.height())).unwrap_or((1, 1));
            let panes = if self.mode == Mode::Side { 2.0 } else { 1.0 };
            let target_w = (avail.x - 12.0) / panes;
            let scale_for = |w: u32, h: u32| -> f32 {
                if self.fit {
                    (target_w / w as f32).min((avail.y - 8.0) / h as f32).min(8.0)
                } else {
                    self.zoom
                }
            };
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| match self.mode {
                Mode::Side => {
                    ui.horizontal_top(|ui| {
                        if let Some(t) = &self.tex_l {
                            let s = scale_for(lw, lh);
                            ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::new(lw as f32 * s, lh as f32 * s)));
                        }
                        if let Some(t) = &self.tex_r {
                            let s = scale_for(rw, rh);
                            ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::new(rw as f32 * s, rh as f32 * s)));
                        }
                    });
                }
                Mode::Difference => {
                    if let Some(t) = &self.tex_d {
                        let sz = t.resolution_vec2();
                        let s = scale_for(sz.x as u32, sz.y as u32);
                        ui.add(egui::Image::new(t).fit_to_exact_size(sz * s));
                    } else {
                        ui.label("Load two pictures to see the difference map.");
                    }
                }
                Mode::Overlay => {
                    let (Some(a), Some(b)) = (&self.tex_l, &self.tex_r) else {
                        ui.label("Load two pictures to overlay them.");
                        return;
                    };
                    let s = scale_for(lw, lh);
                    let size = Vec2::new(lw as f32 * s, lh as f32 * s);
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    ui.painter().image(a.id(), rect, uv, Color32::WHITE);
                    let rs = Vec2::new(rw as f32 * s, rh as f32 * s);
                    let rrect = egui::Rect::from_min_size(rect.min, rs);
                    ui.painter().image(b.id(), rrect, uv, Color32::from_white_alpha((self.blend * 255.0) as u8));
                }
            });
        });
        if reload {
            self.reload();
        } else if rebuild {
            self.dirty = true;
        }
    }
}
