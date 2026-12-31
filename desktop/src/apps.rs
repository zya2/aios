//! Bundled desktop apps: file manager, editor, system/GPU monitor, settings.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::common::*;

fn options(title: &str, w: f32, h: f32) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([w, h]),
        ..Default::default()
    }
}

fn init(ctx: &egui::Context) {
    setup_fonts(ctx);
    apply_theme(ctx, &current_scheme());
}

// ---------------------------------------------------------------- file manager
struct Fm {
    dir: PathBuf,
    selected: Option<PathBuf>,
    rename_text: String,
    renaming: bool,
    new_name: String,
    status: String,
    show_trash: bool,
    clipboard: Option<(PathBuf, bool)>, // (path, cut?)
    empty_trash_armed: bool,
    show_hidden: bool,
    path_text: String,
}

impl Fm {
    fn entries(&self) -> Vec<PathBuf> {
        let base = if self.show_trash {
            trash_dir().join("files")
        } else {
            self.dir.clone()
        };
        let mut v: Vec<PathBuf> = std::fs::read_dir(&base)
            .map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect())
            .unwrap_or_default();
        if !self.show_hidden {
            v.retain(|p| {
                !p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .starts_with('.')
            });
        }
        v.sort_by_key(|p| (!p.is_dir(), p.file_name().unwrap_or_default().to_string_lossy().to_lowercase()));
        v
    }
}

fn icon_for(path: &std::path::Path) -> (&'static str, egui::Color32) {
    if path.is_dir() {
        return ("▣", egui::Color32::from_rgb(0xe8, 0xc8, 0x4a));
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "kirihari" | "vesproj" => ("🎬", egui::Color32::from_rgb(0x2a, 0x9d, 0x8f)),
        "kasane" => ("🎞", egui::Color32::from_rgb(0xb8, 0x5c, 0x9e)),
        "mp4" | "mov" | "mkv" | "avi" | "webm" => ("▶", egui::Color32::from_rgb(0x3a, 0x6e, 0xb8)),
        "mp3" | "wav" | "flac" | "ogg" => ("♪", egui::Color32::from_rgb(0x8a, 0x5c, 0xb8)),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" => ("▦", egui::Color32::from_rgb(0x4a, 0xa8, 0x6a)),
        "txt" | "md" | "rs" | "toml" | "json" => ("▤", egui::Color32::from_rgb(0xf0, 0xf0, 0xe8)),
        _ => ("▢", egui::Color32::from_rgb(0xd8, 0xd8, 0xd8)),
    }
}

impl eframe::App for Fm {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let scheme = current_scheme();
        egui::TopBottomPanel::top("fm-bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("⬆ 上へ").clicked() && !self.show_trash {
                    if let Some(p) = self.dir.parent() {
                        self.dir = p.to_path_buf();
                    }
                }
                if ui.button("🏠 ホーム").clicked() {
                    self.show_trash = false;
                    self.dir = home();
                }
                if ui.button(format!("🗑 ゴミ箱 ({})", trash_count())).clicked() {
                    self.show_trash = true;
                }
                // mounted USB / media
                for base in ["/media", "/run/media"] {
                    if let Ok(rd) = std::fs::read_dir(base) {
                        for e in rd.flatten() {
                            let p = e.path();
                            // /media/<user>/<label> or /media/<label>
                            let mut targets = vec![p.clone()];
                            if let Ok(rd2) = std::fs::read_dir(&p) {
                                targets.extend(rd2.flatten().map(|x| x.path()));
                            }
                            for t in targets {
                                if t.is_dir()
                                    && ui
                                        .button(format!(
                                            "💾 {}",
                                            t.file_name().unwrap_or_default().to_string_lossy()
                                        ))
                                        .clicked()
                                {
                                    self.show_trash = false;
                                    self.dir = t;
                                }
                            }
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                if self.show_trash {
                    ui.label("ゴミ箱");
                } else {
                    ui.label("場所:");
                    let r = ui.text_edit_singleline(&mut self.path_text);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        let p = PathBuf::from(self.path_text.trim());
                        if p.is_dir() {
                            self.dir = p;
                            self.selected = None;
                        } else {
                            self.status = "そのフォルダはありません".into();
                        }
                    }
                    if ui.button("移動").clicked() {
                        let p = PathBuf::from(self.path_text.trim());
                        if p.is_dir() {
                            self.dir = p;
                            self.selected = None;
                        } else {
                            self.status = "そのフォルダはありません".into();
                        }
                    }
                }
                ui.checkbox(&mut self.show_hidden, "隠しファイル");
            });
            ui.horizontal(|ui| {
                if !self.show_trash {
                    ui.label("新規:");
                    ui.text_edit_singleline(&mut self.new_name);
                    if ui.button("フォルダ作成").clicked() && !self.new_name.trim().is_empty() {
                        let p = self.dir.join(self.new_name.trim().replace('/', "_"));
                        self.status = if p.exists() {
                            "同じ名前が既にあります".into()
                        } else {
                            match std::fs::create_dir(&p) {
                                Ok(_) => format!("作成しました: {}", p.display()),
                                Err(e) => format!("失敗: {e}"),
                            }
                        };
                        self.new_name.clear();
                    }
                    if ui.button("ファイル作成").clicked() && !self.new_name.trim().is_empty() {
                        let p = self.dir.join(self.new_name.trim().replace('/', "_"));
                        self.status = if p.exists() {
                            "同じ名前が既にあります（上書きしません）".into()
                        } else {
                            match std::fs::File::create_new(&p) {
                                Ok(_) => format!("作成しました: {}", p.display()),
                                Err(e) => format!("失敗: {e}"),
                            }
                        };
                        self.new_name.clear();
                    }
                    if let Some((src, cut)) = self.clipboard.clone() {
                        let label = if cut { "ここへ移動" } else { "ここへ貼り付け" };
                        if ui.button(label).clicked() {
                            let name = src.file_name().unwrap_or_default().to_string_lossy().to_string();
                            let dest = self.dir.join(&name);
                            self.status = if dest.exists() {
                                "同じ名前が既にあります（上書きしません）".into()
                            } else if src.is_dir() && dest.starts_with(&src) {
                                "フォルダを自分の中へはコピー/移動できません".into()
                            } else if cut {
                                match std::fs::rename(&src, &dest).or_else(|_| {
                                    copy_recursive_pub(&src, &dest).and_then(|_| {
                                        if src.is_dir() { std::fs::remove_dir_all(&src) } else { std::fs::remove_file(&src) }
                                            .map_err(|e| e.to_string())
                                    })
                                }) {
                                    Ok(_) => { self.clipboard = None; format!("移動しました: {}", dest.display()) }
                                    Err(e) => format!("失敗: {e}"),
                                }
                            } else {
                                match copy_recursive_pub(&src, &dest) {
                                    Ok(_) => format!("コピーしました: {}", dest.display()),
                                    Err(e) => format!("失敗: {e}"),
                                }
                            };
                        }
                    }
                }
                if let Some(sel) = self.selected.clone() {
                    if self.show_trash {
                        if ui.button("元に戻す").clicked() {
                            self.status = restore_from_trash(&sel);
                            self.selected = None;
                        }
                        if ui.button("完全に削除").clicked() {
                            let _ = if sel.is_dir() {
                                std::fs::remove_dir_all(&sel)
                            } else {
                                std::fs::remove_file(&sel)
                            };
                            if let Some(n) = sel.file_name() {
                                let _ = std::fs::remove_file(
                                    trash_dir()
                                        .join("info")
                                        .join(format!("{}.trashinfo", n.to_string_lossy())),
                                );
                            }
                            self.selected = None;
                            self.status = "完全に削除しました".into();
                        }
                    } else {
                        if ui.button("開く").clicked() {
                            if sel.is_dir() {
                                self.dir = sel.clone();
                                self.selected = None;
                            } else {
                                open_path(&sel);
                            }
                        }
                        if ui.button("コピー").clicked() {
                            self.clipboard = Some((sel.clone(), false));
                            self.status = "コピーしました（貼り付け先で「ここへ貼り付け」）".into();
                        }
                        if ui.button("切り取り").clicked() {
                            self.clipboard = Some((sel.clone(), true));
                            self.status = "切り取りました（移動先で「ここへ移動」）".into();
                        }
                        if ui.button("名前変更").clicked() {
                            self.renaming = true;
                            self.rename_text = sel
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string();
                        }
                        if ui.button("ゴミ箱へ").clicked() {
                            self.status = match move_to_trash(&sel) {
                                Ok(_) => "ゴミ箱へ移動しました".into(),
                                Err(e) => format!("失敗: {e}"),
                            };
                            self.selected = None;
                        }
                    }
                }
                if self.show_trash {
                    let label = if self.empty_trash_armed {
                        "本当に空にする（元に戻せません）"
                    } else {
                        "ゴミ箱を空にする"
                    };
                    if ui.button(label).clicked() {
                        if self.empty_trash_armed {
                            let _ = std::fs::remove_dir_all(trash_dir().join("files"));
                            let _ = std::fs::remove_dir_all(trash_dir().join("info"));
                            self.selected = None;
                            self.empty_trash_armed = false;
                            self.status = "ゴミ箱を空にしました".into();
                        } else {
                            self.empty_trash_armed = true;
                            self.status = "もう一度押すとゴミ箱を空にします".into();
                        }
                    }
                }
            });
            if self.renaming {
                ui.horizontal(|ui| {
                    ui.label("新しい名前:");
                    ui.text_edit_singleline(&mut self.rename_text);
                    if ui.button("変更").clicked() {
                        if let Some(sel) = self.selected.clone() {
                            let new = self.rename_text.trim();
                            let dest = sel.with_file_name(new);
                            self.status = if new.is_empty() || new.contains('/') || new == ".." {
                                "その名前は使えません".into()
                            } else if dest.exists() && dest != sel {
                                "同じ名前が既にあります（上書きしません）".into()
                            } else { match std::fs::rename(&sel, &dest) {
                                Ok(_) => "名前を変更しました".into(),
                                Err(e) => format!("失敗: {e}"),
                            } };
                            self.selected = Some(dest);
                        }
                        self.renaming = false;
                    }
                    if ui.button("取消").clicked() {
                        self.renaming = false;
                    }
                });
            }
            if let Some(sel) = &self.selected {
                if let Ok(m) = std::fs::metadata(sel) {
                    let size = if m.is_dir() {
                        "フォルダ".to_string()
                    } else if m.len() >= 1_000_000 {
                        format!("{:.1} MB", m.len() as f64 / 1e6)
                    } else if m.len() >= 1000 {
                        format!("{:.1} KB", m.len() as f64 / 1e3)
                    } else {
                        format!("{} B", m.len())
                    };
                    ui.label(format!("選択中: {}（{}）", sel.display(), size));
                }
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
            if !self.show_trash && self.path_text != self.dir.display().to_string()
                && !ui.ctx().memory(|m| m.focused().is_some())
            {
                self.path_text = self.dir.display().to_string();
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let entries = self.entries();
                if entries.is_empty() {
                    ui.label("（空です）");
                }
                let cols = ((ui.available_width() / 110.0) as usize).max(1);
                egui::Grid::new("fm-grid")
                    .num_columns(cols)
                    .spacing([8.0, 8.0])
                    .show(ui, |ui| {
                        for (i, path) in entries.iter().enumerate() {
                            let name = path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string();
                            let (glyph, col) = icon_for(path);
                            let selected = self.selected.as_ref() == Some(path);
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(102.0, 92.0),
                                egui::Sense::click(),
                            );
                            let painter = ui.painter();
                            if selected {
                                bevel(painter, rect, scheme.bevel_light, &scheme);
                            }
                            painter.text(
                                rect.center_top() + egui::vec2(0.0, 26.0),
                                egui::Align2::CENTER_CENTER,
                                glyph,
                                egui::FontId::proportional(38.0),
                                col,
                            );
                            let shown: String = if name.chars().count() > 16 {
                                name.chars().take(15).collect::<String>() + "…"
                            } else {
                                name.clone()
                            };
                            painter.text(
                                rect.center_bottom() - egui::vec2(0.0, 12.0),
                                egui::Align2::CENTER_CENTER,
                                shown,
                                egui::FontId::proportional(12.0),
                                scheme.text,
                            );
                            if resp.clicked() {
                                self.selected = Some(path.clone());
                            }
                            if resp.double_clicked() {
                                if path.is_dir() && !self.show_trash {
                                    self.dir = path.clone();
                                    self.selected = None;
                                } else if !self.show_trash {
                                    open_path(path);
                                }
                            }
                            if (i + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
        });
    }
}

fn restore_from_trash(path: &std::path::Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let info = trash_dir().join("info").join(format!("{name}.trashinfo"));
    let mut dest = home().join(&name);
    if let Ok(text) = std::fs::read_to_string(&info) {
        for line in text.lines() {
            if let Some(p) = line.strip_prefix("Path=") {
                dest = PathBuf::from(p);
            }
        }
    }
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Never silently overwrite an existing file on restore.
    if dest.exists() {
        let stem = dest.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let ext = dest.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let parent = dest.parent().map(|p| p.to_path_buf()).unwrap_or_else(home);
        let mut n = 1;
        loop {
            let cand = parent.join(format!("{stem} ({n}){ext}"));
            if !cand.exists() {
                dest = cand;
                break;
            }
            n += 1;
        }
    }
    // rename fails across devices (USB trash); fall back to copy.
    let moved = std::fs::rename(path, &dest).or_else(|_| {
        std::fs::copy(path, &dest).and_then(|_| std::fs::remove_file(path))
    });
    match moved {
        Ok(_) => {
            let _ = std::fs::remove_file(&info);
            format!("戻しました: {}", dest.display())
        }
        Err(e) => format!("失敗: {e}"),
    }
}

pub fn run_fm(start: Option<String>, show_trash: bool) -> eframe::Result {
    let dir = start.map(PathBuf::from).unwrap_or_else(home);
    eframe::run_native(
        "ファイルマネージャ",
        options("ファイルマネージャ", 860.0, 600.0),
        Box::new(move |cc| {
            init(&cc.egui_ctx);
            let path_text = dir.display().to_string();
            Ok(Box::new(Fm {
                dir,
                selected: None,
                rename_text: String::new(),
                renaming: false,
                new_name: String::new(),
                status: String::new(),
                show_trash,
                clipboard: None,
                empty_trash_armed: false,
                show_hidden: false,
                path_text,
            }))
        }),
    )
}

// ---------------------------------------------------------------- editor
struct Editor {
    path: Option<PathBuf>,
    path_text: String,
    text: String,
    status: String,
    saved_text: String,
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        egui::TopBottomPanel::top("ed-bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("ファイル:");
                ui.text_edit_singleline(&mut self.path_text);
                if ui.button("開く").clicked() {
                    let p = PathBuf::from(self.path_text.trim());
                    match std::fs::read_to_string(&p) {
                        Ok(t) => {
                            self.saved_text = t.clone();
                            self.text = t;
                            self.path = Some(p);
                            self.status = "開きました".into();
                        }
                        Err(e) => self.status = format!("失敗: {e}"),
                    }
                }
                if ui.button("保存").clicked()
                    || ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S))
                {
                    let p = PathBuf::from(self.path_text.trim());
                    if p.as_os_str().is_empty() {
                        self.status = "パスを入力してください".into();
                    } else {
                        let tmp = p.with_extension("aios-tmp");
                        let write_res = std::fs::write(&tmp, &self.text)
                            .and_then(|_| std::fs::rename(&tmp, &p));
                        self.status = match write_res {
                            Ok(_) => {
                                self.path = Some(p);
                                self.saved_text = self.text.clone();
                                "保存しました".into()
                            }
                            Err(e) => format!("失敗: {e}"),
                        };
                    }
                }
                if self.text != self.saved_text {
                    ui.colored_label(egui::Color32::from_rgb(0xb8, 0x5c, 0x00), "● 未保存の変更");
                }
                ui.label(&self.status);
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.text)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .desired_rows(40),
                );
            });
        });
    }
}

pub fn run_editor(file: Option<String>) -> eframe::Result {
    let (path, text) = match &file {
        Some(f) => (
            Some(PathBuf::from(f)),
            std::fs::read_to_string(f).unwrap_or_default(),
        ),
        None => (None, String::new()),
    };
    let path_text = file.clone().unwrap_or_default();
    eframe::run_native(
        "テキストエディタ",
        options("テキストエディタ", 820.0, 600.0),
        Box::new(move |cc| {
            init(&cc.egui_ctx);
            Ok(Box::new(Editor {
                path,
                path_text,
                saved_text: text.clone(),
                text,
                status: String::new(),
            }))
        }),
    )
}

// ---------------------------------------------------------------- monitor
struct Monitor {
    last: Instant,
    cpu_hist: Vec<f32>,
    gpu_hist: Vec<f32>,
    prev_cpu: (u64, u64),
    cpu_pct: f32,
    mem_pct: f32,
    mem_text: String,
    gpu_text: String,
    gpu_pct: Option<f32>,
    renderer: String,
    kernel: String,
    display_text: String,
}

fn read_cpu() -> (u64, u64) {
    if let Ok(s) = std::fs::read_to_string("/proc/stat") {
        if let Some(line) = s.lines().next() {
            let nums: Vec<u64> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|x| x.parse().ok())
                .collect();
            if nums.len() >= 4 {
                let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
                return (nums.iter().sum(), idle);
            }
        }
    }
    (0, 0)
}

fn gpu_info() -> (String, Option<f32>) {
    // aios-gpu.service records which driver it selected and why;
    // show it first so one photo of this screen explains the
    // state (v0.3.2: real GTX 1060 fell back to llvmpipe with no
    // visible reason).
    let mut lines = Vec::new();
    if let Ok(status) = std::fs::read_to_string("/run/aios-gpu.status") {
        for line in status.lines() {
            if let Some(v) = line.strip_prefix("driver=") {
                lines.push(format!("GPUドライバー: {v}"));
            } else if let Some(v) = line.strip_prefix("reason=") {
                lines.push(v.to_string());
            }
        }
    }
    // NVIDIA proprietary
    let mut smi_pct: Option<f32> = None;
    if let Ok(out) = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let pct = text
                .split(',')
                .nth(1)
                .and_then(|s| s.trim().parse::<f32>().ok());
            lines.push(format!("NVIDIA: {text}"));
            // fall through: still show cards + logs below
            smi_pct = pct;
        }
    }
    // DRM sysfs: every card, with the kernel driver actually
    // bound to it. simpledrm (EFI GOP framebuffer, CPU rendering)
    // has no PCI vendor file; label it instead of showing an
    // empty vendor=.
    let mut pct = smi_pct;
    let mut cards: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/sys/class/drm") {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("card") && !name.contains('-') {
                cards.push(name);
            }
        }
    }
    cards.sort();
    for name in cards {
        let dev = PathBuf::from("/sys/class/drm").join(&name).join("device");
        let driver = std::fs::read_link(dev.join("driver"))
            .ok()
            .and_then(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
            })
            .unwrap_or_else(|| "不明".to_string());
        let vendor = std::fs::read_to_string(dev.join("vendor"))
            .unwrap_or_default();
        let vendor = vendor.trim();
        let vendor_name = match vendor {
            "0x10de" => "NVIDIA",
            "0x8086" => "Intel",
            "0x1002" => "AMD",
            "0x1af4" => "virtio",
            "" => "PCIデバイスなし（simpledrm等のフレームバッファ）",
            other => other,
        };
        let busy = std::fs::read_to_string(dev.join("gpu_busy_percent"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok());
        if busy.is_some() {
            pct = busy;
        }
        let vram_used = std::fs::read_to_string(dev.join("mem_info_vram_used"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());
        let vram_total = std::fs::read_to_string(dev.join("mem_info_vram_total"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok());
        let mut line = format!("{name}: ドライバー {driver} / {vendor_name}");
        if let Some(b) = busy {
            line += &format!(" 使用率 {b:.0}%");
        }
        if let (Some(u), Some(t)) = (vram_used, vram_total) {
            line += &format!(" VRAM {:.1}/{:.1} GiB", u as f64 / 1e9, t as f64 / 1e9);
        }
        lines.push(line);
    }
    // v0.3.3: show the actual failure evidence, not just a
    // generic reason. Tail of the aios-gpu log (modprobe exit
    // codes, dmesg NVRM/nouveau lines) plus the Xorg log lines
    // that say which driver/glamor/DRI path X actually took.
    // One photo of this screen should explain llvmpipe.
    if let Ok(log) = std::fs::read_to_string("/var/log/aios-gpu.log") {
        let tail: Vec<&str> = log.lines().rev().take(28).collect();
        if !tail.is_empty() {
            lines.push("--- GPU起動ログ（/var/log/aios-gpu.log 末尾） ---".into());
            for l in tail.iter().rev() {
                lines.push((*l).to_string());
            }
        }
    }
    for path in ["/tmp/xorg.log", "/var/log/Xorg.0.log"] {
        if let Ok(log) = std::fs::read_to_string(path) {
            let hits: Vec<&str> = log
                .lines()
                .filter(|l| {
                    let s = l.to_lowercase();
                    s.contains("modesetting")
                        || s.contains("nvidia")
                        || s.contains("nouveau")
                        || s.contains("glamor")
                        || s.contains("dri")
                        || s.contains("llvmpipe")
                        || s.contains("aiglx")
                        || s.contains("(ee)")
                })
                .rev()
                .take(14)
                .collect();
            if !hits.is_empty() {
                lines.push(format!("--- Xorgログ要点（{path}） ---"));
                for l in hits.iter().rev() {
                    lines.push((*l).trim().to_string());
                }
            }
            break;
        }
    }
    if lines.is_empty() {
        ("GPU情報なし（/sys/class/drm）".into(), None)
    } else {
        (lines.join("\n"), pct)
    }
}

impl Monitor {
    fn refresh(&mut self) {
        let (total, idle) = read_cpu();
        let (pt, pi) = self.prev_cpu;
        if total > pt {
            let dt = (total - pt) as f32;
            let di = idle.saturating_sub(pi) as f32;
            self.cpu_pct = ((dt - di) / dt * 100.0).clamp(0.0, 100.0);
        }
        self.prev_cpu = (total, idle);
        self.cpu_hist.push(self.cpu_pct);
        if self.cpu_hist.len() > 120 {
            self.cpu_hist.remove(0);
        }
        if let Ok(s) = std::fs::read_to_string("/proc/meminfo") {
            let mut total_kb = 0f64;
            let mut avail_kb = 0f64;
            for line in s.lines() {
                if let Some(v) = line.strip_prefix("MemTotal:") {
                    total_kb = v.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
                }
                if let Some(v) = line.strip_prefix("MemAvailable:") {
                    avail_kb = v.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
                }
            }
            if total_kb > 0.0 {
                self.mem_pct = ((total_kb - avail_kb) / total_kb * 100.0) as f32;
                self.mem_text = format!(
                    "{:.1} / {:.1} GiB",
                    (total_kb - avail_kb) / 1048576.0,
                    total_kb / 1048576.0
                );
            }
        }
        self.display_text = current_display_text();
        let (gtext, gpct) = gpu_info();
        self.gpu_text = gtext;
        self.gpu_pct = gpct;
        self.gpu_hist.push(gpct.unwrap_or(0.0));
        if self.gpu_hist.len() > 120 {
            self.gpu_hist.remove(0);
        }
    }
}

fn history_graph(ui: &mut egui::Ui, hist: &[f32], label: &str, scheme: &Scheme) {
    ui.label(label);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 70.0), egui::Sense::hover());
    let painter = ui.painter();
    bevel(painter, rect, egui::Color32::from_rgb(0x18, 0x22, 0x1e), scheme);
    if hist.len() > 1 {
        let points: Vec<egui::Pos2> = hist
            .iter()
            .enumerate()
            .map(|(i, v)| {
                egui::pos2(
                    rect.left() + 2.0 + (rect.width() - 4.0) * i as f32 / 119.0,
                    rect.bottom() - 2.0 - (rect.height() - 4.0) * (v / 100.0).clamp(0.0, 1.0),
                )
            })
            .collect();
        painter.add(egui::Shape::line(
            points,
            egui::Stroke::new(1.5, egui::Color32::from_rgb(0x5c, 0xe8, 0x8a)),
        ));
    }
}

impl eframe::App for Monitor {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if self.last.elapsed() > Duration::from_millis(700) {
            self.refresh();
            self.last = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_millis(700));
        let scheme = current_scheme();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("システム / GPU モニタ");
            ui.label(format!("カーネル: {}", self.kernel));
            ui.label(format!("OpenGLレンダラ: {}", self.renderer));
            ui.label(&self.display_text);
            history_graph(ui, &self.cpu_hist, &format!("CPU {:.0}%", self.cpu_pct), &scheme);
            ui.add(egui::ProgressBar::new(self.mem_pct / 100.0).text(format!("メモリ {} ({:.0}%)", self.mem_text, self.mem_pct)));
            match self.gpu_pct {
                Some(p) => history_graph(ui, &self.gpu_hist, &format!("GPU {p:.0}%"), &scheme),
                None => {
                    ui.label("GPU使用率: 取得できません（下のドライバー表示を確認してください）");
                }
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(380.0)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(&self.gpu_text)
                            .monospace()
                            .size(11.0),
                    );
                });
            if ui.button("GPUデモを開く").clicked() {
                launch_self("gpudemo", &[]);
            }
        });
    }
}

pub fn run_monitor() -> eframe::Result {
    let renderer = std::process::Command::new("glxinfo")
        .arg("-B")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find(|l| l.contains("OpenGL renderer"))
                .unwrap_or("不明")
                .trim()
                .to_string()
        })
        .unwrap_or_else(|_| "glxinfoなし".into());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .unwrap_or_default()
        .trim()
        .to_string();
    eframe::run_native(
        "システムモニタ",
        options("システム / GPU モニタ", 760.0, 720.0),
        Box::new(move |cc| {
            init(&cc.egui_ctx);
            let mut m = Monitor {
                last: Instant::now() - Duration::from_secs(1),
                cpu_hist: Vec::new(),
                gpu_hist: Vec::new(),
                prev_cpu: read_cpu(),
                cpu_pct: 0.0,
                mem_pct: 0.0,
                mem_text: String::new(),
                gpu_text: String::new(),
                gpu_pct: None,
                renderer,
                kernel,
                display_text: String::new(),
            };
            m.refresh();
            Ok(Box::new(m))
        }),
    )
}

// ---------------------------------------------------------------- display modes
/// One xrandr mode with every refresh rate the monitor offers
/// for it (v0.3.4: refresh-rate selection in Settings).
#[derive(Clone, Debug, PartialEq)]
struct DisplayMode {
    name: String,
    rates: Vec<String>,
    current_rate: Option<String>,
    preferred_rate: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct DisplayOutput {
    name: String,
    modes: Vec<DisplayMode>,
    current_mode: String,
}

impl DisplayOutput {
    fn current(&self) -> Option<&DisplayMode> {
        self.modes.iter().find(|m| m.name == self.current_mode)
    }
    fn current_rate(&self) -> Option<&str> {
        self.current().and_then(|m| m.current_rate.as_deref())
    }
}

/// Parse `xrandr --query`. Mode lines look like:
/// `   1920x1080     60.00*+  59.94    50.00`
/// (`*` = current rate, `+` = preferred rate; interlaced modes
/// carry an `i` suffix on the rate).
fn parse_xrandr(text: &str) -> Vec<DisplayOutput> {
    let mut outputs: Vec<DisplayOutput> = Vec::new();
    for line in text.lines() {
        if !line.starts_with(' ') && line.contains(" connected") {
            let name = line.split_whitespace().next().unwrap_or("").to_string();
            // current mode looks like 1920x1080+0+0 in the header
            let current_mode = line
                .split_whitespace()
                .find(|t| t.contains('x') && t.contains('+'))
                .and_then(|t| t.split('+').next())
                .unwrap_or("")
                .to_string();
            outputs.push(DisplayOutput {
                name,
                modes: Vec::new(),
                current_mode,
            });
        } else if line.starts_with("   ") {
            let Some(out) = outputs.last_mut() else { continue };
            let mut toks = line.split_whitespace();
            let Some(mode_name) = toks.next() else { continue };
            if !mode_name.contains('x') {
                continue;
            }
            let mut mode = DisplayMode {
                name: mode_name.to_string(),
                rates: Vec::new(),
                current_rate: None,
                preferred_rate: None,
            };
            for tok in toks {
                let rate = tok.trim_end_matches(['*', '+']);
                // rates are numeric, optionally with an `i` suffix
                let numeric = rate.trim_end_matches('i');
                if numeric.is_empty()
                    || !numeric.chars().all(|c| c.is_ascii_digit() || c == '.')
                {
                    continue;
                }
                if tok.contains('*') {
                    mode.current_rate = Some(rate.to_string());
                }
                if tok.contains('+') {
                    mode.preferred_rate = Some(rate.to_string());
                }
                if !mode.rates.iter().any(|r| r == rate) {
                    mode.rates.push(rate.to_string());
                }
            }
            if let Some(existing) = out.modes.iter_mut().find(|m| m.name == mode.name) {
                for r in mode.rates {
                    if !existing.rates.contains(&r) {
                        existing.rates.push(r);
                    }
                }
                if existing.current_rate.is_none() {
                    existing.current_rate = mode.current_rate;
                }
                if existing.preferred_rate.is_none() {
                    existing.preferred_rate = mode.preferred_rate;
                }
            } else {
                out.modes.push(mode);
            }
        }
    }
    outputs
}

/// "1920x1080 @ 60.00Hz" for every connected output (monitor).
fn current_display_text() -> String {
    let outputs = parse_xrandr(&cmd_out("xrandr", &["--query"]));
    if outputs.is_empty() {
        return "画面: 不明（xrandr）".to_string();
    }
    outputs
        .iter()
        .map(|o| match (o.current_mode.is_empty(), o.current_rate()) {
            (false, Some(r)) => format!("画面: {} {} @ {}Hz", o.name, o.current_mode, r),
            (false, None) => format!("画面: {} {}", o.name, o.current_mode),
            _ => format!("画面: {}（表示なし）", o.name),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod xrandr_tests {
    use super::*;

    #[test]
    fn parses_modes_and_rates() {
        let text = "Screen 0: minimum 320 x 200, current 1920 x 1080, maximum 16384 x 16384\n\
            DP-0 connected primary 1920x1080+0+0 (normal left inverted right x axis y axis) 527mm x 296mm\n   \
            1920x1080     60.00*+  59.94    50.00\n   \
            1920x1080i    60.00    50.00\n   \
            1280x720      60.00    50.00\n\
            HDMI-0 disconnected (normal left inverted right x axis y axis)\n";
        let outs = parse_xrandr(text);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].name, "DP-0");
        assert_eq!(outs[0].current_mode, "1920x1080");
        assert_eq!(outs[0].current_rate(), Some("60.00"));
        let m = &outs[0].modes[0];
        assert_eq!(m.rates, vec!["60.00", "59.94", "50.00"]);
        assert_eq!(m.preferred_rate.as_deref(), Some("60.00"));
        assert_eq!(outs[0].modes.len(), 3);
    }

    #[test]
    fn parses_high_refresh_and_no_current() {
        let text = "DP-1 connected 2560x1440+0+0 (normal) 600mm x 340mm\n   \
            2560x1440    165.00*  144.00+ 120.00  60.00\n\
            eDP-1 connected (normal) 310mm x 170mm\n   \
            1920x1080     60.02+  48.00\n";
        let outs = parse_xrandr(text);
        assert_eq!(outs.len(), 2);
        assert_eq!(outs[0].current_rate(), Some("165.00"));
        assert_eq!(outs[0].modes[0].preferred_rate.as_deref(), Some("144.00"));
        assert_eq!(outs[1].current_mode, "");
        assert_eq!(outs[1].current_rate(), None);
    }
}

// ---------------------------------------------------------------- settings
struct Settings {
    tab: usize,
    status: String,
    // display
    outputs: Vec<DisplayOutput>,
    scale_pct: u32,
    // network
    net_text: String,
    wifi_list: Vec<(String, String, bool)>, // ssid, signal, in-use
    wifi_ssid: String,
    wifi_password: String,
    // audio
    volume: f32,
    muted: bool,
    sinks: Vec<(String, String, bool)>, // id, name, default
    // appearance
    scheme_idx: usize,
    wallpaper: usize,
    // keyboard/mouse
    kb_layout: String,
    mouse_speed: f32,
    // datetime
    tz: String,
    ntp: bool,
    // password
    cur_password: String,
    new_password: String,
    confirm_password: String,
    // power
    confirm_power: Option<&'static str>,
    blank_min: u32,
    // about (cached once, never per-frame)
    about_text: String,
}

/// Run a command, returning (success, stdout+stderr trimmed).
fn cmd_run(cmd: &str, args: &[&str]) -> (bool, String) {
    match std::process::Command::new(cmd).args(args).output() {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if !err.is_empty() {
                if !s.is_empty() {
                    s.push('\n');
                }
                s.push_str(&err);
            }
            (o.status.success(), s)
        }
        Err(e) => (false, format!("{cmd} 実行失敗: {e}")),
    }
}

fn cmd_out(cmd: &str, args: &[&str]) -> String {
    cmd_run(cmd, args).1
}

impl Settings {
    fn refresh_display(&mut self) {
        self.outputs = parse_xrandr(&cmd_out("xrandr", &["--query"]));
        self.scale_pct = setting_get("scale_pct")
            .and_then(|s| s.parse().ok())
            .unwrap_or(100);
    }

    /// Apply mode (+rate when given). On failure, re-apply the
    /// previous mode/rate so the screen never stays broken, and
    /// report the reason (v0.3.4 refresh-rate selection).
    fn apply_display(&mut self, name: &str, mode: &str, rate: Option<&str>) {
        let prev = self
            .outputs
            .iter()
            .find(|o| o.name == name)
            .map(|o| (o.current_mode.clone(), o.current_rate().map(str::to_string)));
        let mut args = vec!["--output", name, "--mode", mode];
        if let Some(r) = rate {
            args.push("--rate");
            args.push(r);
        }
        let (ok, out) = cmd_run("xrandr", &args);
        if ok {
            setting_set("display_output", name);
            setting_set("display_mode", mode);
            match rate {
                Some(r) => setting_set("display_rate", r),
                None => setting_set("display_rate", ""),
            }
            self.status = match rate {
                Some(r) => format!("{name} を {mode} @ {r}Hz にしました（次回ログイン後も保持）"),
                None => format!("{name} を {mode} にしました（次回ログイン後も保持）"),
            };
        } else {
            // revert to the previous mode/rate
            if let Some((pm, pr)) = prev {
                if !pm.is_empty() {
                    let mut rargs = vec!["--output", name, "--mode", pm.as_str()];
                    if let Some(r) = pr.as_deref() {
                        rargs.push("--rate");
                        rargs.push(r);
                    }
                    let _ = cmd_run("xrandr", &rargs);
                }
            }
            self.status = format!("失敗したため元の表示に戻しました: {out}");
        }
        self.refresh_display();
    }

    fn refresh_network(&mut self) {
        let dev = cmd_out(
            "nmcli",
            &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"],
        );
        let ip = cmd_out("ip", &["-brief", "address"]);
        self.net_text = format!("デバイス:\n{dev}\n\nアドレス:\n{ip}");
    }

    fn refresh_wifi(&mut self) {
        let _ = cmd_run("nmcli", &["device", "wifi", "rescan"]);
        let text = cmd_out(
            "nmcli",
            &["-t", "-f", "IN-USE,SSID,SIGNAL", "device", "wifi", "list"],
        );
        self.wifi_list.clear();
        for line in text.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 3 && !parts[1].is_empty() {
                self.wifi_list.push((
                    parts[1].to_string(),
                    parts[2].to_string(),
                    parts[0] == "*",
                ));
            }
        }
    }

    fn refresh_audio(&mut self) {
        let v = cmd_out("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]);
        // "Volume: 0.50" or "Volume: 0.50 [MUTED]"
        self.muted = v.contains("MUTED");
        if let Some(f) = v
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<f32>().ok())
        {
            self.volume = f;
        }
        self.sinks.clear();
        let text = cmd_out("wpctl", &["status"]);
        let mut in_sinks = false;
        for line in text.lines() {
            if line.contains("Sinks:") {
                in_sinks = true;
                continue;
            }
            if in_sinks {
                if line.contains("Sources:") || line.contains("Filters:") {
                    break;
                }
                // " │  *   42. Built-in Audio Analog Stereo [vol: 0.50]"
                let t = line.trim().trim_start_matches(['│', '├', '└', '─', ' ']);
                let is_default = t.starts_with('*');
                let t = t.trim_start_matches('*').trim();
                if let Some((id, rest)) = t.split_once('.') {
                    if id.trim().chars().all(|c| c.is_ascii_digit()) && !id.trim().is_empty() {
                        let name = rest
                            .split('[')
                            .next()
                            .unwrap_or(rest)
                            .trim()
                            .to_string();
                        self.sinks
                            .push((id.trim().to_string(), name, is_default));
                    }
                }
            }
        }
    }

    fn refresh_datetime(&mut self) {
        self.tz = cmd_out("timedatectl", &["show", "-p", "Timezone", "--value"]);
        if self.tz.is_empty() {
            self.tz = std::fs::read_to_string("/etc/timezone")
                .unwrap_or_else(|_| "Asia/Tokyo".into())
                .trim()
                .to_string();
        }
        self.ntp = cmd_out("timedatectl", &["show", "-p", "NTP", "--value"]) == "yes";
    }

    fn refresh(&mut self) {
        match self.tab {
            0 => self.refresh_display(),
            1 => {
                self.refresh_network();
                self.refresh_wifi();
            }
            2 => self.refresh_audio(),
            5 => self.refresh_datetime(),
            _ => {}
        }
    }
}

impl eframe::App for Settings {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        egui::SidePanel::left("set-tabs").show(ctx, |ui| {
            ui.heading("設定");
            for (i, name) in [
                "画面",
                "ネットワーク",
                "音",
                "外観",
                "キーボード・マウス",
                "日時",
                "パスワード",
                "電源",
                "このOSについて",
            ]
            .iter()
            .enumerate()
            {
                if ui.selectable_label(self.tab == i, *name).clicked() {
                    self.tab = i;
                    self.status.clear();
                    self.refresh();
                }
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
            match self.tab {
                0 => {
                    ui.heading("画面");
                    if self.outputs.is_empty() {
                        ui.label("接続中のディスプレイが見つかりません（xrandr）");
                    }
                    let outputs = self.outputs.clone();
                    for out in &outputs {
                        let cur_rate = out.current_rate().unwrap_or("不明");
                        ui.label(format!(
                            "{}（現在: {} @ {}Hz）",
                            out.name,
                            if out.current_mode.is_empty() { "不明" } else { &out.current_mode },
                            cur_rate
                        ));
                        ui.label("解像度:");
                        ui.horizontal_wrapped(|ui| {
                            for mode in out.modes.iter().take(12) {
                                let label = if mode.name == out.current_mode {
                                    format!("● {}", mode.name)
                                } else {
                                    mode.name.clone()
                                };
                                if ui.button(label).clicked() {
                                    // keep the current rate when the new
                                    // mode offers it, else preferred rate
                                    let rate = out
                                        .current_rate()
                                        .filter(|r| mode.rates.iter().any(|x| x == r))
                                        .map(str::to_string)
                                        .or_else(|| mode.preferred_rate.clone());
                                    self.apply_display(
                                        &out.name.clone(),
                                        &mode.name.clone(),
                                        rate.as_deref(),
                                    );
                                }
                            }
                        });
                        if let Some(mode) = out.current() {
                            ui.label(format!(
                                "リフレッシュレート（{} で選べるもの）:",
                                mode.name
                            ));
                            ui.horizontal_wrapped(|ui| {
                                for rate in &mode.rates {
                                    let label = if Some(rate.as_str()) == mode.current_rate.as_deref() {
                                        format!("● {rate}Hz")
                                    } else {
                                        format!("{rate}Hz")
                                    };
                                    if ui.button(label).clicked() {
                                        self.apply_display(
                                            &out.name.clone(),
                                            &mode.name.clone(),
                                            Some(rate.as_str()),
                                        );
                                    }
                                }
                            });
                        }
                    }
                    ui.separator();
                    ui.label("表示の拡大率（文字の大きさ）");
                    ui.horizontal(|ui| {
                        for pct in [100u32, 125, 150, 175, 200] {
                            let label = if pct == self.scale_pct {
                                format!("● {pct}%")
                            } else {
                                format!("{pct}%")
                            };
                            if ui.button(label).clicked() {
                                self.scale_pct = pct;
                                setting_set("scale_pct", &pct.to_string());
                                // Xft.dpi drives winit/egui scaling for new windows
                                let dpi = (96.0 * pct as f32 / 100.0) as u32;
                                let _ = std::fs::write(
                                    home().join(".Xresources"),
                                    format!("Xft.dpi: {dpi}\n"),
                                );
                                let (ok, out) =
                                    cmd_run("xrdb", &["-merge", &home().join(".Xresources").to_string_lossy()]);
                                self.status = if ok {
                                    format!("拡大率 {pct}% を保存しました（新しいウィンドウから有効、再ログインで全体に反映）")
                                } else {
                                    format!("保存しましたが xrdb 失敗: {out}")
                                };
                            }
                        }
                    });
                    if ui.button("再取得").clicked() {
                        self.refresh_display();
                    }
                }
                1 => {
                    ui.heading("ネットワーク");
                    ui.label(&self.net_text);
                    if ui.button("再取得").clicked() {
                        self.refresh_network();
                    }
                    ui.separator();
                    ui.heading("Wi-Fi");
                    if self.wifi_list.is_empty() {
                        ui.label("Wi-Fiネットワークが見つかりません（有線接続中、またはWi-Fiデバイスなし）");
                    }
                    let wifi = self.wifi_list.clone();
                    for (ssid, signal, in_use) in &wifi {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} {}（電波 {}%）",
                                if *in_use { "●" } else { "○" },
                                ssid,
                                signal
                            ));
                            if !in_use && ui.button("選択").clicked() {
                                self.wifi_ssid = ssid.clone();
                            }
                            if *in_use && ui.button("切断").clicked() {
                                let (ok, out) =
                                    cmd_run("nmcli", &["connection", "down", ssid]);
                                self.status = if ok {
                                    format!("{ssid} を切断しました")
                                } else {
                                    format!("失敗: {out}")
                                };
                                self.refresh();
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label("SSID:");
                        ui.text_edit_singleline(&mut self.wifi_ssid);
                    });
                    ui.horizontal(|ui| {
                        ui.label("パスワード:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.wifi_password)
                                .password(true),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Wi-Fiに接続").clicked()
                            && !self.wifi_ssid.trim().is_empty()
                        {
                            let ssid = self.wifi_ssid.trim().to_string();
                            let (ok, out) = if self.wifi_password.is_empty() {
                                cmd_run("nmcli", &["device", "wifi", "connect", &ssid])
                            } else {
                                cmd_run(
                                    "nmcli",
                                    &[
                                        "device",
                                        "wifi",
                                        "connect",
                                        &ssid,
                                        "password",
                                        &self.wifi_password.clone(),
                                    ],
                                )
                            };
                            self.status = if ok {
                                format!("{ssid} に接続しました")
                            } else {
                                format!("接続失敗: {out}")
                            };
                            self.wifi_password.clear();
                            self.refresh();
                        }
                        if ui.button("Wi-Fi再スキャン").clicked() {
                            self.refresh_wifi();
                        }
                    });
                }
                2 => {
                    ui.heading("音");
                    let mut v = self.volume;
                    if ui
                        .add(egui::Slider::new(&mut v, 0.0..=1.0).text("音量"))
                        .changed()
                    {
                        self.volume = v;
                        let (ok, out) = cmd_run(
                            "wpctl",
                            &[
                                "set-volume",
                                "@DEFAULT_AUDIO_SINK@",
                                &format!("{v:.2}"),
                            ],
                        );
                        if !ok {
                            self.status = format!("音量変更失敗（PipeWire未起動？）: {out}");
                        }
                    }
                    ui.horizontal(|ui| {
                        let label = if self.muted {
                            "ミュート解除"
                        } else {
                            "ミュート"
                        };
                        if ui.button(label).clicked() {
                            let _ = cmd_run(
                                "wpctl",
                                &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
                            );
                            self.refresh_audio();
                        }
                        if ui.button("テスト音").clicked() {
                            launch(
                                "speaker-test",
                                &["-t", "sine", "-f", "880", "-l", "1", "-P", "2"],
                            );
                            self.status = "テスト音を再生中（880Hz）".into();
                        }
                        if ui.button("再取得").clicked() {
                            self.refresh_audio();
                        }
                    });
                    ui.separator();
                    ui.label("出力先");
                    if self.sinks.is_empty() {
                        ui.label("出力デバイスが見つかりません");
                    }
                    let sinks = self.sinks.clone();
                    for (id, name, is_default) in &sinks {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} {}",
                                if *is_default { "●" } else { "○" },
                                name
                            ));
                            if !is_default && ui.button("使う").clicked() {
                                let (ok, out) = cmd_run("wpctl", &["set-default", id]);
                                self.status = if ok {
                                    format!("出力先を {name} にしました")
                                } else {
                                    format!("失敗: {out}")
                                };
                                self.refresh_audio();
                            }
                        });
                    }
                }
                3 => {
                    ui.heading("外観（カラースキーム）");
                    for (i, s) in SCHEMES.iter().enumerate() {
                        if ui
                            .selectable_label(self.scheme_idx == i, s.name)
                            .clicked()
                        {
                            self.scheme_idx = i;
                            set_scheme(i);
                            apply_theme(ctx, s);
                            self.status =
                                "保存しました（デスクトップとウィンドウ枠は次回ログインから）"
                                    .into();
                        }
                    }
                    ui.separator();
                    ui.heading("壁紙");
                    for (i, name) in ["藍染グラデーション＋波紋", "グラデーションのみ", "単色"]
                        .iter()
                        .enumerate()
                    {
                        if ui.selectable_label(self.wallpaper == i, *name).clicked() {
                            self.wallpaper = i;
                            setting_set("wallpaper", &i.to_string());
                            self.status = "壁紙を変更しました（すぐ反映）".into();
                        }
                    }
                }
                4 => {
                    ui.heading("キーボード");
                    ui.horizontal(|ui| {
                        for (code, label) in [("jp", "日本語配列 (jp)"), ("us", "英語配列 (us)")] {
                            let shown = if self.kb_layout == code {
                                format!("● {label}")
                            } else {
                                label.to_string()
                            };
                            if ui.button(shown).clicked() {
                                let (ok, out) =
                                    cmd_run("setxkbmap", &["-layout", code]);
                                if ok {
                                    self.kb_layout = code.to_string();
                                    setting_set("kb_layout", code);
                                    self.status = format!(
                                        "キーボード配列を {label} にしました（保持されます）"
                                    );
                                } else {
                                    self.status = format!("失敗: {out}");
                                }
                            }
                        }
                    });
                    ui.label("日本語入力の切替: Ctrl+Space / 半角・全角キー / 下バーの「あ/A」");
                    ui.separator();
                    ui.heading("マウス");
                    let mut sp = self.mouse_speed;
                    if ui
                        .add(egui::Slider::new(&mut sp, -1.0..=1.0).text("ポインタ速度"))
                        .changed()
                    {
                        self.mouse_speed = sp;
                        setting_set("mouse_speed", &format!("{sp:.2}"));
                        apply_mouse_speed(sp);
                        self.status = "マウス速度を保存しました".into();
                    }
                }
                5 => {
                    ui.heading("日時");
                    ui.label(format!("現在: {}", now_local_string()));
                    ui.label(format!("タイムゾーン: {}", self.tz));
                    ui.horizontal_wrapped(|ui| {
                        for tz in [
                            "Asia/Tokyo",
                            "UTC",
                            "Asia/Seoul",
                            "Asia/Shanghai",
                            "Europe/London",
                            "America/New_York",
                            "America/Los_Angeles",
                        ] {
                            let label = if tz == self.tz {
                                format!("● {tz}")
                            } else {
                                tz.to_string()
                            };
                            if ui.button(label).clicked() {
                                let (ok, out) = cmd_run(
                                    "sudo",
                                    &["/usr/local/bin/aios-set-timezone", tz],
                                );
                                self.status = if ok {
                                    format!("タイムゾーンを {tz} にしました")
                                } else {
                                    format!("失敗: {out}")
                                };
                                self.refresh_datetime();
                            }
                        }
                    });
                    let mut ntp = self.ntp;
                    if ui.checkbox(&mut ntp, "ネットワーク時刻同期 (NTP)").changed() {
                        let (ok, out) = cmd_run(
                            "sudo",
                            &[
                                "/usr/local/bin/aios-set-timezone",
                                if ntp { "ntp-on" } else { "ntp-off" },
                            ],
                        );
                        self.status = if ok {
                            if ntp {
                                "NTP同期を有効にしました".into()
                            } else {
                                "NTP同期を無効にしました".into()
                            }
                        } else {
                            format!("失敗: {out}")
                        };
                        self.refresh_datetime();
                    }
                    if ui.button("再取得").clicked() {
                        self.refresh_datetime();
                    }
                }
                6 => {
                    ui.heading("ログインパスワード変更");
                    ui.label("初期パスワードは creative です。変更すると次回ログインから有効で、システムのパスワードも同時に変わります。");
                    ui.horizontal(|ui| {
                        ui.label("現在のパスワード:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.cur_password)
                                .password(true),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("新しいパスワード:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_password)
                                .password(true),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("確認:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.confirm_password)
                                .password(true),
                        );
                    });
                    if ui.button("変更する").clicked() {
                        if !crate::login::check_password(&self.cur_password) {
                            self.status = "現在のパスワードが違います".into();
                        } else if self.new_password.len() < 4 {
                            self.status = "新しいパスワードは4文字以上にしてください".into();
                        } else if self.new_password != self.confirm_password {
                            self.status = "確認用パスワードが一致しません".into();
                        } else {
                            self.status = crate::login::set_password(&self.new_password);
                            // sync system password via helper (stdin)
                            use std::io::Write;
                            if let Ok(mut child) = std::process::Command::new("sudo")
                                .arg("/usr/local/bin/aios-set-password")
                                .stdin(std::process::Stdio::piped())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn()
                            {
                                if let Some(mut stdin) = child.stdin.take() {
                                    // helper uses `read -r`, which fails
                                    // on EOF without a trailing newline
                                    let _ = writeln!(stdin, "{}", self.new_password);
                                }
                                let synced = child
                                    .wait()
                                    .map(|st| st.success())
                                    .unwrap_or(false);
                                if !synced {
                                    self.status = "ログイン用パスワードは変更しましたが、システムパスワードの同期に失敗しました".into();
                                }
                            }
                            self.cur_password.clear();
                            self.new_password.clear();
                            self.confirm_password.clear();
                        }
                    }
                }
                7 => {
                    ui.heading("電源");
                    if let Ok(cap) =
                        std::fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
                    {
                        let st = std::fs::read_to_string(
                            "/sys/class/power_supply/BAT0/status",
                        )
                        .unwrap_or_default();
                        ui.label(format!("バッテリー: {}% ({})", cap.trim(), st.trim()));
                    } else {
                        ui.label("バッテリー: なし（AC電源）");
                    }
                    ui.separator();
                    ui.label("画面を消すまでの時間");
                    ui.horizontal(|ui| {
                        for min in [0u32, 5, 10, 30] {
                            let label = if min == self.blank_min {
                                format!("● {}", if min == 0 { "消さない".into() } else { format!("{min}分") })
                            } else if min == 0 {
                                "消さない".to_string()
                            } else {
                                format!("{min}分")
                            };
                            if ui.button(label).clicked() {
                                self.blank_min = min;
                                setting_set("blank_min", &min.to_string());
                                apply_blank(min);
                                self.status = "保存しました".into();
                            }
                        }
                    });
                    ui.separator();
                    match self.confirm_power {
                        None => {
                            ui.horizontal(|ui| {
                                if ui.button("スリープ").clicked() {
                                    launch("sudo", &["systemctl", "suspend"]);
                                }
                                if ui.button("再起動").clicked() {
                                    self.confirm_power = Some("reboot");
                                }
                                if ui.button("電源を切る").clicked() {
                                    self.confirm_power = Some("poweroff");
                                }
                            });
                        }
                        Some(action) => {
                            ui.label(if action == "reboot" {
                                "再起動しますか？（保存していない作業は失われます）"
                            } else {
                                "電源を切りますか？（保存していない作業は失われます）"
                            });
                            ui.horizontal(|ui| {
                                if ui.button("はい").clicked() {
                                    launch("sudo", &["systemctl", action]);
                                    self.confirm_power = None;
                                }
                                if ui.button("やめる").clicked() {
                                    self.confirm_power = None;
                                }
                            });
                        }
                    }
                }
                _ => {
                    ui.heading("このOSについて");
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(
                            egui::vec2(72.0, 72.0),
                            egui::Sense::hover(),
                        );
                        draw_logo(ui.painter(), r.center(), 34.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{OS_NAME} ({OS_NAME_EN})"))
                                    .strong()
                                    .size(24.0),
                            );
                            ui.label(format!("バージョン {VERSION}"));
                            ui.label("クリエイティブ・ワークステーション");
                        });
                    });
                    ui.label(&self.about_text);
                    ui.label("搭載: Kirihari / Kasane / ファイルマネージャ / 端末 / ブラウザ");
                    ui.label("日本語入力: fcitx5 + mozc（Ctrl+Space / 半角・全角で切替）");
                }
            }
            if !self.status.is_empty() {
                ui.separator();
                ui.label(&self.status);
            }
            });
        });
    }
}

fn apply_mouse_speed(speed: f32) {
    // libinput accel speed on every pointer device xinput lists
    let text = cmd_out("xinput", &["list", "--id-only"]);
    for id in text.lines() {
        let id = id.trim();
        if !id.is_empty() {
            let _ = cmd_run(
                "xinput",
                &[
                    "set-prop",
                    id,
                    "libinput Accel Speed",
                    &format!("{speed:.2}"),
                ],
            );
        }
    }
}

fn apply_blank(min: u32) {
    if min == 0 {
        let _ = cmd_run("xset", &["s", "off", "-dpms"]);
    } else {
        let secs = (min * 60).to_string();
        let _ = cmd_run("xset", &["s", &secs, &secs]);
        let _ = cmd_run("xset", &["dpms", &secs, &secs, &secs]);
    }
}

pub fn run_settings() -> eframe::Result {
    eframe::run_native(
        "設定",
        options("設定", 780.0, 560.0),
        Box::new(|cc| {
            init(&cc.egui_ctx);
            // About info gathered once (glxinfo/nvidia-smi are slow;
            // calling them per frame made the old settings crawl).
            let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
                .unwrap_or_default()
                .trim()
                .to_string();
            let gl = cmd_out("glxinfo", &["-B"]);
            let gl_line = gl
                .lines()
                .filter(|l| {
                    l.contains("OpenGL renderer") || l.contains("OpenGL version")
                })
                .collect::<Vec<_>>()
                .join("\n");
            let nv = cmd_out(
                "nvidia-smi",
                &[
                    "--query-gpu=name,driver_version",
                    "--format=csv,noheader",
                ],
            );
            let nv_line = if nv.is_empty() || nv.contains("失敗") {
                "NVIDIAドライバー: 未使用（nouveau/Mesa）".to_string()
            } else {
                format!("NVIDIA: {nv}")
            };
            let disk = cmd_out("df", &["-h", "/"]);
            let about_text = format!(
                "カーネル: {kernel}\n{gl_line}\n{nv_line}\n\nディスク:\n{disk}"
            );
            let mut s = Settings {
                tab: 0,
                status: String::new(),
                outputs: Vec::new(),
                scale_pct: 100,
                net_text: String::new(),
                wifi_list: Vec::new(),
                wifi_ssid: String::new(),
                wifi_password: String::new(),
                volume: 0.5,
                muted: false,
                sinks: Vec::new(),
                scheme_idx: SCHEMES
                    .iter()
                    .position(|x| x.name == current_scheme().name)
                    .unwrap_or(0),
                wallpaper: wallpaper_style(),
                kb_layout: setting_get("kb_layout").unwrap_or_else(|| "jp".into()),
                mouse_speed: setting_get("mouse_speed")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0),
                tz: String::new(),
                ntp: false,
                cur_password: String::new(),
                new_password: String::new(),
                confirm_password: String::new(),
                confirm_power: None,
                blank_min: setting_get("blank_min")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0),
                about_text,
            };
            s.refresh();
            Ok(Box::new(s))
        }),
    )
}

// ---------------------------------------------------------------- installer
struct DiskInfo {
    path: String,
    model: String,
    size_gb: f64,
    transport: String,
    removable: bool,
    contents: String,
}

struct Installer {
    disks: Vec<DiskInfo>,
    selected: Option<usize>,
    understood: bool,
    confirm_text: String,
    running: bool,
    progress: f32,
    status: String,
    log: Vec<String>,
    rx: Option<std::sync::mpsc::Receiver<String>>,
    finished: Option<bool>,
}

impl Installer {
    fn refresh(&mut self) {
        self.disks.clear();
        self.selected = None;
        self.understood = false;
        self.confirm_text.clear();
        let text = cmd_out("sudo", &["/usr/local/bin/aios-install", "list"]);
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() >= 6 && f[0].starts_with("/dev/") {
                self.disks.push(DiskInfo {
                    path: f[0].to_string(),
                    model: f[1].to_string(),
                    size_gb: f[2].parse::<f64>().unwrap_or(0.0) / 1_073_741_824.0,
                    transport: f[3].to_string(),
                    removable: f[4] == "1",
                    contents: f[5].to_string(),
                });
            }
        }
        if self.disks.is_empty() {
            self.status = "インストール先にできるディスクが見つかりません（起動メディアは候補から外しています）".into();
        } else {
            self.status = "インストール先のディスクを選んでください".into();
        }
    }

    fn start(&mut self) {
        let Some(idx) = self.selected else { return };
        let target = self.disks[idx].path.clone();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        self.rx = Some(rx);
        self.running = true;
        self.finished = None;
        self.progress = 0.0;
        self.log.clear();
        self.status = "インストール中です。電源を切らないでください".into();
        std::thread::spawn(move || {
            use std::io::{BufRead, BufReader};
            let child = std::process::Command::new("sudo")
                .args(["/usr/local/bin/aios-install", "install", &target,
                       "--confirm-erase", &target])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn();
            match child {
                Ok(mut c) => {
                    // Drain stderr too: an unread pipe fills at
                    // 64KB and blocks the installer mid-run.
                    if let Some(err) = c.stderr.take() {
                        let tx2 = tx.clone();
                        std::thread::spawn(move || {
                            for line in BufReader::new(err).lines().map_while(Result::ok) {
                                let _ = tx2.send(format!("FAILED {line}"));
                            }
                        });
                    }
                    if let Some(out) = c.stdout.take() {
                        for line in BufReader::new(out).lines().map_while(Result::ok) {
                            let _ = tx.send(line);
                        }
                    }
                    let ok = c.wait().map(|s| s.success()).unwrap_or(false);
                    let _ = tx.send(if ok { "__EXIT_OK__".into() } else { "__EXIT_NG__".into() });
                }
                Err(e) => {
                    let _ = tx.send(format!("FAILED 起動できません: {e}"));
                    let _ = tx.send("__EXIT_NG__".into());
                }
            }
        });
    }
}

impl eframe::App for Installer {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            while let Ok(line) = rx.try_recv() {
                if let Some(rest) = line.strip_prefix("PROGRESS ") {
                    let mut it = rest.splitn(2, ' ');
                    if let Some(p) = it.next().and_then(|s| s.parse::<f32>().ok()) {
                        self.progress = p / 100.0;
                    }
                    if let Some(m) = it.next() {
                        self.status = m.to_string();
                    }
                } else if line == "__EXIT_OK__" {
                    self.running = false;
                    self.finished = Some(true);
                    self.progress = 1.0;
                    self.status = "インストールが完了しました。USBを抜いて再起動し、UEFIのブートメニューでインストール先ディスクを選んでください".into();
                } else if line == "__EXIT_NG__" {
                    self.running = false;
                    if self.finished.is_none() {
                        self.finished = Some(false);
                    }
                } else if let Some(m) = line.strip_prefix("FAILED ") {
                    self.finished = Some(false);
                    self.status = format!("失敗しました: {m}");
                    self.log.push(line);
                } else if line != "DONE" {
                    self.log.push(line);
                    if self.log.len() > 200 {
                        self.log.remove(0);
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("内蔵ディスクへインストール");
            ui.label("USBから起動中の藍OSを、内蔵ディスク（予備SSDなど）へコピーします。");
            ui.colored_label(
                egui::Color32::from_rgb(0xd8, 0x40, 0x30),
                "⚠ 選んだディスクの中身は全部消えます。Windowsが入っているディスクは絶対に選ばないでください。",
            );
            ui.label("起動中のUSBメモリは候補から自動で外しています。");
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.running, egui::Button::new("ディスク一覧を更新")).clicked() {
                    self.refresh();
                }
                ui.label(&self.status);
            });
            ui.add_space(6.0);
            let mut clicked: Option<usize> = None;
            for (i, d) in self.disks.iter().enumerate() {
                let label = format!(
                    "{}　{}　{:.1}GB　接続:{}　{}\n　現在の内容: {}",
                    d.path, d.model, d.size_gb, d.transport,
                    if d.removable { "（リムーバブル）" } else { "（内蔵）" },
                    d.contents
                );
                if ui.add_enabled(!self.running,
                    egui::SelectableLabel::new(self.selected == Some(i), label)).clicked() {
                    clicked = Some(i);
                }
            }
            if let Some(i) = clicked {
                self.selected = Some(i);
                self.understood = false;
                self.confirm_text.clear();
            }
            if let Some(i) = self.selected {
                let d = &self.disks[i];
                ui.separator();
                ui.colored_label(
                    egui::Color32::from_rgb(0xd8, 0x40, 0x30),
                    format!("{}（{} / {:.1}GB）の中身を全部消して藍OSを入れます。元に戻せません。",
                            d.path, d.model, d.size_gb),
                );
                ui.checkbox(&mut self.understood,
                    "このディスクの中身が全部消えることを理解しました");
                ui.horizontal(|ui| {
                    ui.label("確認のため「消去」と入力:");
                    ui.text_edit_singleline(&mut self.confirm_text);
                });
                let ready = self.understood && self.confirm_text.trim() == "消去" && !self.running;
                if ui.add_enabled(ready,
                    egui::Button::new("このディスクへインストールする")).clicked() {
                    self.start();
                }
            }
            if self.running || self.finished.is_some() {
                ui.separator();
                ui.add(egui::ProgressBar::new(self.progress)
                    .text(format!("{:.0}%", self.progress * 100.0)));
                match self.finished {
                    Some(true) => { ui.colored_label(egui::Color32::from_rgb(0x2a, 0x9d, 0x4a), "✔ 完了しました"); }
                    Some(false) => { ui.colored_label(egui::Color32::from_rgb(0xd8, 0x40, 0x30),
                        "✘ 失敗しました。対象ディスクは中途半端な状態の可能性があります。下の記録を確認してください"); }
                    None => {}
                }
                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                    for l in &self.log {
                        ui.monospace(l);
                    }
                });
            }
        });
    }
}

pub fn run_installer() -> eframe::Result {
    eframe::run_native(
        "インストーラー",
        options("内蔵ディスクへインストール", 720.0, 640.0),
        Box::new(|cc| {
            init(&cc.egui_ctx);
            let mut inst = Installer {
                disks: Vec::new(),
                selected: None,
                understood: false,
                confirm_text: String::new(),
                running: false,
                progress: 0.0,
                status: String::new(),
                log: Vec::new(),
                rx: None,
                finished: None,
            };
            inst.refresh();
            Ok(Box::new(inst))
        }),
    )
}
