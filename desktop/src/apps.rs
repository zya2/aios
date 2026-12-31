//! Bundled desktop apps: file manager, editor, system/GPU monitor, settings.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::common::*;

fn options(title: &str, app_id: &str, w: f32, h: f32) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_app_id(app_id)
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
    /// Internal drag-move source (drag an entry onto a folder).
    drag_src: Option<PathBuf>,
    /// Entry rectangles from the last frame, for right-click
    /// targeting and drag-drop hit testing.
    entry_rects: Vec<(PathBuf, egui::Rect)>,
    central_rect: egui::Rect,
    /// Right-click menu: (position, target entry or None=blank).
    menu: Option<(egui::Pos2, Option<PathBuf>)>,
    menu_rect: egui::Rect,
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

    // ---- actions shared by toolbar buttons and right-click menu.
    // Every one verifies the result before claiming success.
    fn act_open(&mut self, path: &PathBuf) {
        if path.is_dir() && !self.show_trash {
            self.dir = path.clone();
            self.selected = None;
            self.status.clear();
        } else if !self.show_trash {
            self.status = match open_path(path) {
                Ok(_) => format!("開いています: {}", path.display()),
                Err(e) => format!("開けませんでした: {e}"),
            };
        }
    }

    fn act_copy(&mut self, path: &PathBuf) {
        self.clipboard = Some((path.clone(), false));
        self.status = "コピーしました（貼り付け先で「ここへ貼り付け」）".into();
    }

    fn act_cut(&mut self, path: &PathBuf) {
        self.clipboard = Some((path.clone(), true));
        self.status = "切り取りました（移動先で「ここへ移動」）".into();
    }

    fn act_rename_start(&mut self, path: &PathBuf) {
        self.selected = Some(path.clone());
        self.renaming = true;
        self.rename_text = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
    }

    fn act_trash(&mut self, path: &PathBuf) {
        self.status = match move_to_trash(path) {
            Ok(_) => "ゴミ箱へ移動しました".into(),
            Err(e) => format!("失敗: {e}"),
        };
        if !path.exists() {
            self.selected = None;
        }
    }

    fn act_paste(&mut self) {
        let Some((src, cut)) = self.clipboard.clone() else {
            self.status = "貼り付けるものがありません（先にコピー/切り取り）".into();
            return;
        };
        if !src.exists() {
            self.status = format!("元のファイルがもうありません: {}", src.display());
            self.clipboard = None;
            return;
        }
        let name = src.file_name().unwrap_or_default().to_string_lossy().to_string();
        let dest = self.dir.join(&name);
        if dest.exists() {
            self.status = "同じ名前が既にあります（上書きしません）".into();
            return;
        }
        if src.is_dir() && dest.starts_with(&src) {
            self.status = "フォルダを自分の中へはコピー/移動できません".into();
            return;
        }
        let result = if cut { move_to(&src, &dest) } else { copy_to(&src, &dest) };
        self.status = match result {
            Ok(_) => {
                if cut {
                    self.clipboard = None;
                    format!("移動しました: {}", dest.display())
                } else {
                    format!("コピーしました: {}", dest.display())
                }
            }
            Err(e) => format!("失敗: {e}"),
        };
    }

    fn act_new(&mut self, folder: bool, auto_name: bool) {
        let raw = if auto_name {
            if folder { "新しいフォルダ".to_string() } else { "新しいファイル.txt".to_string() }
        } else {
            self.new_name.trim().replace('/', "_")
        };
        if raw.is_empty() {
            self.status = "名前を入力してください".into();
            return;
        }
        let p = if auto_name {
            unique_dest(&self.dir, &raw)
        } else {
            self.dir.join(&raw)
        };
        if p.exists() {
            self.status = "同じ名前が既にあります（上書きしません）".into();
            return;
        }
        let result = if folder {
            std::fs::create_dir(&p).map_err(|e| e.to_string())
        } else {
            std::fs::File::create_new(&p).map(|_| ()).map_err(|e| e.to_string())
        };
        match result {
            Ok(_) if p.exists() => {
                self.status = format!("作成しました: {}", p.display());
                self.selected = Some(p);
                if folder && auto_name {
                    // Immediately offer renaming the auto-named folder.
                    if let Some(sel) = self.selected.clone() {
                        self.act_rename_start(&sel);
                    }
                }
                if !auto_name {
                    self.new_name.clear();
                }
            }
            Ok(_) => self.status = "作成したはずのものを確認できません".into(),
            Err(e) => self.status = format!("失敗: {e}"),
        }
    }

    fn act_delete_permanent(&mut self, path: &PathBuf) {
        let removed = if path.is_dir() && !path.is_symlink() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        match removed {
            Ok(_) if !path.exists() => {
                let mut note = String::new();
                if let Some(n) = path.file_name() {
                    let info = trash_dir()
                        .join("info")
                        .join(format!("{}.trashinfo", n.to_string_lossy()));
                    if info.exists() && std::fs::remove_file(&info).is_err() {
                        note = "（ゴミ箱の記録ファイルだけ残りました）".into();
                    }
                }
                self.selected = None;
                self.status = format!("完全に削除しました{note}");
            }
            Ok(_) => self.status = "削除したはずのものが残っています".into(),
            Err(e) => self.status = format!("削除に失敗しました: {e}"),
        }
    }

    fn act_empty_trash(&mut self) {
        let files = trash_dir().join("files");
        let info = trash_dir().join("info");
        let mut errors = Vec::new();
        for d in [&files, &info] {
            if d.exists() {
                if let Err(e) = std::fs::remove_dir_all(d) {
                    errors.push(e.to_string());
                }
            }
        }
        // Recreate the layout so later trash operations and the
        // count display keep working.
        let _ = std::fs::create_dir_all(&files);
        let _ = std::fs::create_dir_all(&info);
        let remaining = trash_count();
        self.selected = None;
        self.empty_trash_armed = false;
        self.status = if errors.is_empty() && remaining == 0 {
            "ゴミ箱を空にしました".into()
        } else {
            format!(
                "ゴミ箱を空にできませんでした（{}件残っています）{}",
                remaining,
                if errors.is_empty() {
                    String::new()
                } else {
                    format!(": {}", errors.join("; "))
                }
            )
        };
    }

    /// Import files dropped from another window (XDND via winit's
    /// dropped_files). Copies — never moves — and uniquifies
    /// names instead of refusing, reporting per-file results.
    fn import_dropped(&mut self, paths: Vec<PathBuf>) {
        if self.show_trash {
            self.status = "ゴミ箱にはドロップできません（フォルダを開いてください）".into();
            return;
        }
        let mut ok = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for src in &paths {
            let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string()) else {
                failures.push(format!("{}: 名前がありません", src.display()));
                continue;
            };
            if src.parent() == Some(self.dir.as_path()) {
                failures.push(format!("{name}: 同じフォルダの中です"));
                continue;
            }
            let dest = unique_dest(&self.dir, &name);
            match copy_to(src, &dest) {
                Ok(_) => ok += 1,
                Err(e) => failures.push(format!("{name}: {e}")),
            }
        }
        self.status = if failures.is_empty() {
            format!("{ok}件をコピーして取り込みました")
        } else if ok > 0 {
            format!("{ok}件取り込み、{}件失敗: {}", failures.len(), failures.join("; "))
        } else {
            format!("取り込みに失敗しました: {}", failures.join("; "))
        };
    }

    /// Internal drag-move: entry dropped onto a folder entry.
    fn drag_move(&mut self, src: PathBuf, target_dir: PathBuf) {
        if src == target_dir {
            return;
        }
        if src.is_dir() && target_dir.starts_with(&src) {
            self.status = "フォルダを自分の中へは移動できません".into();
            return;
        }
        let name = src.file_name().unwrap_or_default().to_string_lossy().to_string();
        let dest = target_dir.join(&name);
        if dest.exists() {
            self.status = format!(
                "移動先に同じ名前があります（上書きしません）: {}",
                dest.display()
            );
            return;
        }
        self.status = match move_to(&src, &dest) {
            Ok(_) => format!("移動しました: {}", dest.display()),
            Err(e) => format!("移動に失敗しました: {e}"),
        };
        if !src.exists() {
            self.selected = None;
        }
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
        // ---- external drag-and-drop import (XDND)
        let dropped: Vec<PathBuf> = ctx
            .input(|i| i.raw.dropped_files.clone())
            .iter()
            .filter_map(|f| f.path.clone())
            .collect();
        if !dropped.is_empty() {
            self.import_dropped(dropped);
        }
        let hovering_drop = ctx.input(|i| !i.raw.hovered_files.is_empty());

        // ---- right-click detection (own popup; deterministic
        // hit-testing against last frame's entry rectangles)
        if ctx.input(|i| i.pointer.button_released(egui::PointerButton::Secondary)) {
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                if std::env::var_os("AIOS_DEBUG_MENU").is_some() {
                    eprintln!("fm secondary release at {pos:?} central={:?}", self.central_rect);
                }
                if self.central_rect.contains(pos) {
                    let target = self
                        .entry_rects
                        .iter()
                        .find(|(_, r)| r.contains(pos))
                        .map(|(p, _)| p.clone());
                    if let Some(t) = &target {
                        self.selected = Some(t.clone());
                    }
                    // Keep the popup inside the window.
                    let pos = egui::pos2(
                        pos.x.min(self.central_rect.right() - 236.0).max(self.central_rect.left()),
                        pos.y.min(self.central_rect.bottom() - 320.0).max(self.central_rect.top()),
                    );
                    self.menu = Some((pos, target));
                }
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.menu = None;
        }

        egui::TopBottomPanel::top("fm-bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("⬆ 上へ").clicked() && !self.show_trash {
                    if let Some(p) = self.dir.parent() {
                        self.dir = p.to_path_buf();
                        self.selected = None;
                    }
                }
                if ui.button("🏠 ホーム").clicked() {
                    self.show_trash = false;
                    self.dir = home();
                    self.selected = None;
                }
                if ui.button(format!("🗑 ゴミ箱 ({})", trash_count())).clicked() {
                    self.show_trash = true;
                    self.selected = None;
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
                                    self.selected = None;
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
                    let go = (r.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        || ui.button("移動").clicked();
                    if go {
                        let p = PathBuf::from(self.path_text.trim());
                        if p.is_dir() {
                            self.dir = p;
                            self.selected = None;
                            self.status.clear();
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
                    if ui.button("フォルダ作成").clicked() {
                        self.act_new(true, false);
                    }
                    if ui.button("ファイル作成").clicked() {
                        self.act_new(false, false);
                    }
                    if let Some((_, cut)) = self.clipboard.clone() {
                        let label = if cut { "ここへ移動" } else { "ここへ貼り付け" };
                        if ui.button(label).clicked() {
                            self.act_paste();
                        }
                    }
                }
                if let Some(sel) = self.selected.clone() {
                    if self.show_trash {
                        if ui.button("元に戻す").clicked() {
                            self.status = restore_from_trash(&sel);
                            if !sel.exists() {
                                self.selected = None;
                            }
                        }
                        if ui.button("完全に削除").clicked() {
                            self.act_delete_permanent(&sel);
                        }
                    } else {
                        if ui.button("開く").clicked() {
                            self.act_open(&sel);
                        }
                        if ui.button("コピー").clicked() {
                            self.act_copy(&sel);
                        }
                        if ui.button("切り取り").clicked() {
                            self.act_cut(&sel);
                        }
                        if ui.button("名前変更").clicked() {
                            self.act_rename_start(&sel);
                        }
                        if ui.button("ゴミ箱へ").clicked() {
                            self.act_trash(&sel);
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
                            self.act_empty_trash();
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
                            if new.is_empty()
                                || new.contains('/')
                                || new == ".."
                                || new == "."
                            {
                                self.status = "その名前は使えません".into();
                            } else if dest == sel {
                                self.status = "名前は変わっていません".into();
                                self.renaming = false;
                            } else if dest.exists() {
                                self.status = "同じ名前が既にあります（上書きしません）".into();
                            } else {
                                match std::fs::rename(&sel, &dest) {
                                    Ok(_) if dest.exists() && !sel.exists() => {
                                        self.status = "名前を変更しました".into();
                                        self.selected = Some(dest);
                                        self.renaming = false;
                                    }
                                    Ok(_) => {
                                        self.status =
                                            "変更後の状態を確認できません".into()
                                    }
                                    Err(e) => {
                                        self.status = format!("失敗: {e}");
                                    }
                                }
                            }
                        } else {
                            self.renaming = false;
                        }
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
            self.central_rect = ui.max_rect();
            let mut new_rects: Vec<(PathBuf, egui::Rect)> = Vec::new();
            let mut drag_stopped_at: Option<egui::Pos2> = None;
            egui::ScrollArea::vertical()
                .drag_to_scroll(false)
                .show(ui, |ui| {
                let entries = self.entries();
                if entries.is_empty() {
                    ui.label("（空です）右クリックで新規フォルダ、ドラッグ&ドロップで取り込み");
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
                                egui::Sense::click_and_drag(),
                            );
                            new_rects.push((path.clone(), rect));
                            let painter = ui.painter();
                            if selected {
                                bevel(painter, rect, scheme.bevel_light, &scheme);
                            }
                            if self.drag_src.as_ref() == Some(path) {
                                painter.rect_stroke(
                                    rect,
                                    0.0,
                                    egui::Stroke::new(2.0, scheme.accent),
                                );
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
                            if resp.double_clicked() && !self.show_trash {
                                let p = path.clone();
                                self.act_open(&p);
                            }
                            if resp.drag_started() && !self.show_trash {
                                self.drag_src = Some(path.clone());
                                self.selected = Some(path.clone());
                            }
                            if resp.drag_stopped() {
                                drag_stopped_at =
                                    ctx.input(|i| i.pointer.hover_pos());
                            }
                            if (i + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
            self.entry_rects = new_rects;
            if let Some(pos) = drag_stopped_at {
                if let Some(src) = self.drag_src.take() {
                    let target = self
                        .entry_rects
                        .iter()
                        .find(|(p, r)| r.contains(pos) && *p != src && p.is_dir())
                        .map(|(p, _)| p.clone());
                    if let Some(t) = target {
                        self.drag_move(src, t);
                    }
                }
            }
            // drag ghost label following the pointer
            if let Some(src) = &self.drag_src {
                if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                    let name = src
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    ui.painter().text(
                        pos + egui::vec2(14.0, 18.0),
                        egui::Align2::LEFT_TOP,
                        format!("移動: {name}（フォルダの上で離す）"),
                        egui::FontId::proportional(13.0),
                        scheme.text,
                    );
                }
            }
            if hovering_drop {
                let rect = ui.max_rect();
                ui.painter().rect_stroke(
                    rect.shrink(6.0),
                    0.0,
                    egui::Stroke::new(3.0, scheme.accent),
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "離すとこのフォルダへコピーして取り込みます",
                    egui::FontId::proportional(20.0),
                    scheme.text,
                );
            }
        });

        // ---- right-click popup menu
        if let Some((pos, target)) = self.menu.clone() {
            let mut action: Option<&'static str> = None;
            let area = egui::Area::new(egui::Id::new("fm-context-menu"))
                .fixed_pos(pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(scheme.panel)
                        .stroke(egui::Stroke::new(1.5, scheme.bevel_dark))
                        .inner_margin(egui::Margin::same(4.0))
                        .show(ui, |ui| {
                            ui.set_width(220.0);
                            let mut item = |ui: &mut egui::Ui,
                                            label: &str,
                                            id: &'static str,
                                            enabled: bool| {
                                if ui
                                    .add_enabled(
                                        enabled,
                                        egui::Button::new(label)
                                            .min_size(egui::vec2(220.0, 26.0)),
                                    )
                                    .clicked()
                                {
                                    action = Some(id);
                                }
                            };
                            match &target {
                                Some(path) => {
                                    ui.label(
                                        path.file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .to_string(),
                                    );
                                    ui.separator();
                                    if self.show_trash {
                                        item(ui, "元に戻す", "restore", true);
                                        item(ui, "完全に削除", "delete", true);
                                    } else {
                                        item(ui, "開く", "open", true);
                                        if !path.is_dir() {
                                            item(ui, "テキストエディタで開く", "editor", true);
                                        }
                                        ui.separator();
                                        item(ui, "コピー", "copy", true);
                                        item(ui, "切り取り", "cut", true);
                                        item(ui, "名前変更", "rename", true);
                                        ui.separator();
                                        item(ui, "ゴミ箱へ", "trash", true);
                                    }
                                }
                                None => {
                                    if self.show_trash {
                                        item(ui, "ゴミ箱を空にする", "empty-trash", true);
                                    } else {
                                        let can_paste = self.clipboard.is_some();
                                        item(
                                            ui,
                                            if self
                                                .clipboard
                                                .as_ref()
                                                .map(|(_, cut)| *cut)
                                                .unwrap_or(false)
                                            {
                                                "ここへ移動（貼り付け）"
                                            } else {
                                                "貼り付け"
                                            },
                                            "paste",
                                            can_paste,
                                        );
                                        ui.separator();
                                        item(ui, "新規フォルダ", "new-folder", true);
                                        item(ui, "新規ファイル", "new-file", true);
                                        ui.separator();
                                        item(ui, "ホームへ", "home", true);
                                        item(ui, "上のフォルダへ", "up", self.dir.parent().is_some());
                                        item(
                                            ui,
                                            if self.show_hidden {
                                                "隠しファイルを隠す"
                                            } else {
                                                "隠しファイルを表示"
                                            },
                                            "hidden",
                                            true,
                                        );
                                        item(ui, "更新", "refresh", true);
                                    }
                                }
                            }
                        });
                });
            self.menu_rect = area.response.rect;
            // primary click outside the menu closes it
            if action.is_none()
                && ctx.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
            {
                if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
                    if !self.menu_rect.contains(p) {
                        self.menu = None;
                    }
                }
            }
            if let Some(id) = action {
                self.menu = None;
                match (id, &target) {
                    ("open", Some(p)) => { let p = p.clone(); self.act_open(&p); }
                    ("editor", Some(p)) => {
                        self.status = match launch_self_result(
                            "editor",
                            &[&p.to_string_lossy()],
                        ) {
                            Ok(_) => format!("エディタで開いています: {}", p.display()),
                            Err(e) => format!("開けませんでした: {e}"),
                        };
                    }
                    ("copy", Some(p)) => { let p = p.clone(); self.act_copy(&p); }
                    ("cut", Some(p)) => { let p = p.clone(); self.act_cut(&p); }
                    ("rename", Some(p)) => { let p = p.clone(); self.act_rename_start(&p); }
                    ("trash", Some(p)) => { let p = p.clone(); self.act_trash(&p); }
                    ("restore", Some(p)) => {
                        self.status = restore_from_trash(p);
                        if !p.exists() {
                            self.selected = None;
                        }
                    }
                    ("delete", Some(p)) => { let p = p.clone(); self.act_delete_permanent(&p); }
                    ("empty-trash", None) => {
                        self.empty_trash_armed = true;
                        self.status =
                            "上の「本当に空にする」を押すとゴミ箱を空にします".into();
                    }
                    ("paste", None) => self.act_paste(),
                    ("new-folder", None) => self.act_new(true, true),
                    ("new-file", None) => self.act_new(false, true),
                    ("home", None) => {
                        self.dir = home();
                        self.selected = None;
                    }
                    ("up", None) => {
                        if let Some(p) = self.dir.parent() {
                            self.dir = p.to_path_buf();
                            self.selected = None;
                        }
                    }
                    ("hidden", None) => self.show_hidden = !self.show_hidden,
                    ("refresh", None) => {
                        self.status = format!("更新しました（{}件）", self.entries().len());
                    }
                    _ => {}
                }
            }
        }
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
        if let Err(e) = std::fs::create_dir_all(parent) {
            return format!("戻し先のフォルダを作れません: {e}");
        }
    }
    // Never silently overwrite an existing file on restore.
    if dest.exists() {
        let parent = dest.parent().map(|p| p.to_path_buf()).unwrap_or_else(home);
        let fname = dest
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        dest = unique_dest(&parent, &fname);
    }
    // move_to handles directories and cross-device copies, and
    // reports partial success honestly.
    match move_to(path, &dest) {
        Ok(_) => {
            let mut note = String::new();
            if info.exists() && std::fs::remove_file(&info).is_err() {
                note = "（ゴミ箱の記録ファイルだけ残りました）".into();
            }
            format!("戻しました: {}{note}", dest.display())
        }
        Err(e) => format!("失敗: {e}"),
    }
}

pub fn run_fm(start: Option<String>, show_trash: bool) -> eframe::Result {
    let (dir, status) = match start.map(PathBuf::from) {
        Some(d) if d.is_dir() => (d, String::new()),
        Some(d) => (
            home(),
            format!("指定されたフォルダがありません（ホームを開きました）: {}", d.display()),
        ),
        None => (home(), String::new()),
    };
    eframe::run_native(
        "ファイルマネージャ",
        options("ファイルマネージャ", "creative-fm", 860.0, 600.0),
        Box::new(move |cc| {
            init(&cc.egui_ctx);
            let path_text = dir.display().to_string();
            Ok(Box::new(Fm {
                dir,
                selected: None,
                rename_text: String::new(),
                renaming: false,
                new_name: String::new(),
                status,
                show_trash,
                clipboard: None,
                empty_trash_armed: false,
                show_hidden: false,
                path_text,
                drag_src: None,
                entry_rects: Vec::new(),
                central_rect: egui::Rect::NOTHING,
                menu: None,
                menu_rect: egui::Rect::NOTHING,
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
                        // Temp sibling (append, never replace the
                        // extension) + rename + read-back verify.
                        let tmp = PathBuf::from(format!(
                            "{}.aios-tmp-{}",
                            p.display(),
                            std::process::id()
                        ));
                        let write_res = std::fs::write(&tmp, &self.text)
                            .and_then(|_| std::fs::rename(&tmp, &p))
                            .map_err(|e| e.to_string())
                            .and_then(|_| {
                                match std::fs::read_to_string(&p) {
                                    Ok(t) if t == self.text => Ok(()),
                                    Ok(_) => Err(
                                        "保存した内容が読み戻しと一致しません".into(),
                                    ),
                                    Err(e) => {
                                        Err(format!("保存後に読み戻せません: {e}"))
                                    }
                                }
                            });
                        if write_res.is_err() {
                            let _ = std::fs::remove_file(&tmp);
                        }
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
    // If the requested file cannot be read, say so and clear the
    // path: silently showing an empty buffer with the path set
    // meant "保存" would overwrite the original with nothing.
    let (path, text, path_text, status) = match &file {
        Some(f) => match std::fs::read_to_string(f) {
            Ok(t) => (Some(PathBuf::from(f)), t, f.clone(), String::new()),
            Err(e) => (
                None,
                String::new(),
                String::new(),
                format!("開けませんでした（{f}）: {e}"),
            ),
        },
        None => (None, String::new(), String::new(), String::new()),
    };
    eframe::run_native(
        "テキストエディタ",
        options("テキストエディタ", "creative-editor", 820.0, 600.0),
        Box::new(move |cc| {
            init(&cc.egui_ctx);
            Ok(Box::new(Editor {
                path,
                path_text,
                saved_text: text.clone(),
                text,
                status,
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
    diag_text: String,
    diag_at: Instant,
    nvenc_test: String,
    refresh_count: u32,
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
        // nvidia-smi + log tails + xrandr are comparatively
        // expensive; run them every 4th refresh (~2.8s), CPU and
        // memory every refresh (~0.7s).
        self.refresh_count = self.refresh_count.wrapping_add(1);
        if self.refresh_count % 4 == 1 || self.gpu_text.is_empty() {
            self.display_text = current_display_text();
            let (gtext, gpct) = gpu_info();
            self.gpu_text = gtext;
            self.gpu_pct = gpct;
        }
        self.gpu_hist.push(self.gpu_pct.unwrap_or(0.0));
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
            ui.label(egui::RichText::new("実機診断（実測）").strong());
            if self.diag_at.elapsed() > Duration::from_secs(5) {
                self.diag_text = diagnostics_text();
                self.diag_at = Instant::now();
            }
            ui.label(
                egui::RichText::new(&self.diag_text)
                    .monospace()
                    .size(12.0),
            );
            ui.horizontal(|ui| {
                if ui.button("診断を再取得").clicked() {
                    self.diag_text = diagnostics_text();
                    self.diag_at = Instant::now();
                }
                if ui.button("NVENC実エンコードテスト").clicked() {
                    self.nvenc_test = nvenc_encode_test();
                }
                if ui.button("GPUデモを開く").clicked() {
                    if !launch_self("gpudemo", &[]) {
                        self.nvenc_test = "GPUデモを起動できませんでした".into();
                    }
                }
            });
            if !self.nvenc_test.is_empty() {
                ui.label(&self.nvenc_test);
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(&self.gpu_text)
                            .monospace()
                            .size(11.0),
                    );
                });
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
        options("システム / GPU モニタ", "creative-monitor", 820.0, 820.0),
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
                diag_text: diagnostics_text(),
                diag_at: Instant::now(),
                nvenc_test: String::new(),
                refresh_count: 0,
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


// ---------------------------------------------------------------- diagnostics
/// Parse one `key = value;` / `key = "value";` line of picom.conf.
fn picom_conf_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim().trim_end_matches(';');
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

/// Which NVENC encoders an `ffmpeg -encoders` listing offers.
fn nvenc_encoders(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .filter(|name| name.ends_with("_nvenc"))
        .map(|name| name.to_string())
        .collect()
}

/// logind CanSuspend reply: `s "yes"` / `s "na"` / …
fn parse_can_suspend(text: &str) -> Option<String> {
    let t = text.trim();
    let start = t.find('"')?;
    let end = t.rfind('"')?;
    (end > start).then(|| t[start + 1..end].to_string())
}

fn proc_cmdline(pid: &str) -> String {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .map(|b| String::from_utf8_lossy(&b).replace('\0', " "))
        .unwrap_or_default()
}

fn pgrep_pids(pattern: &str, exact: bool) -> Vec<String> {
    let mut args = vec!["-f"];
    if exact {
        args = vec!["-x"];
    }
    args.push(pattern);
    let (ok, out) = cmd_run("pgrep", &args);
    if !ok {
        return Vec::new();
    }
    out.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

fn log_tail(path: &str) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| t.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim().to_string()))
        .unwrap_or_default()
}

/// One-photo hardware diagnostics: every line is measured, and
/// anything that cannot be measured says so with the reason.
/// Shown in the monitor (refreshed) and Settings > このOSについて.
fn diagnostics_text() -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(current_display_text());

    // compositor
    let picom_pids = pgrep_pids("picom", true);
    if picom_pids.is_empty() {
        let tail = log_tail("/tmp/picom.log");
        lines.push(format!(
            "コンポジタ(picom): 動いていません{}",
            if tail.is_empty() {
                "（/tmp/picom.log に記録なし）".to_string()
            } else {
                format!("（ログ末尾: {tail}）")
            }
        ));
    } else {
        let pid = &picom_pids[0];
        let cmdline = proc_cmdline(pid);
        let conf = std::fs::read_to_string("/etc/xdg/picom.conf").unwrap_or_default();
        let backend = if cmdline.contains("--backend") {
            cmdline
                .split_whitespace()
                .skip_while(|t| *t != "--backend")
                .nth(1)
                .unwrap_or("不明")
                .to_string()
        } else {
            picom_conf_value(&conf, "backend")
                .unwrap_or_else(|| "取得できません（picom.confにbackendなし）".into())
        };
        let vsync = picom_conf_value(&conf, "vsync")
            .unwrap_or_else(|| "取得できません".into());
        // Is a compositor actually owning the CM selection?
        let (cm_ok, cm_out) = cmd_run("xprop", &["-root", "_NET_WM_CM_S0"]);
        let cm = if cm_ok && cm_out.contains("window id") {
            "所有者あり"
        } else if cm_ok {
            "所有者なし"
        } else {
            "取得できません（xprop失敗）"
        };
        lines.push(format!(
            "コンポジタ(picom): 稼働中 pid={pid} backend={backend} vsync={vsync} CM:{cm}"
        ));
    }

    // file-dialog portal
    let portal = pgrep_pids("xdg-desktop-portal$", false);
    let portal_gtk = pgrep_pids("xdg-desktop-portal-gtk", false);
    let portals_conf = std::fs::read_to_string("/etc/xdg-desktop-portal/portals.conf")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.trim().strip_prefix("default=").map(|v| v.trim().to_string()))
        })
        .unwrap_or_else(|| "取得できません".into());
    let dbus = std::env::var("DBUS_SESSION_BUS_ADDRESS")
        .map(|v| if v.is_empty() { "空".to_string() } else { "あり".to_string() })
        .unwrap_or_else(|_| "なし".into());
    if portal.is_empty() {
        let tail = log_tail("/tmp/portal.log");
        lines.push(format!(
            "ファイルダイアログ(ポータル): 本体が動いていません（設定default={portals_conf}, D-Bus:{dbus}）{}",
            if tail.is_empty() { String::new() } else { format!(" ログ末尾: {tail}") }
        ));
    } else {
        lines.push(format!(
            "ファイルダイアログ(ポータル): 本体pid={} GTKバックエンド:{} 設定default={} D-Bus:{}",
            portal[0],
            if portal_gtk.is_empty() {
                "未起動（ダイアログ要求時に起動）".to_string()
            } else {
                format!("pid={}", portal_gtk[0])
            },
            portals_conf,
            dbus
        ));
    }

    // NVENC: encoder presence + GPU response. Presence alone is
    // not proof an encode succeeds; the monitor has a real
    // encode test button for that.
    let (ff_ok, ff_out) = cmd_run("ffmpeg", &["-hide_banner", "-encoders"]);
    let encoders = if ff_ok { nvenc_encoders(&ff_out) } else { Vec::new() };
    let (smi_ok, smi_out) = cmd_run(
        "nvidia-smi",
        &["--query-gpu=name,driver_version", "--format=csv,noheader"],
    );
    let encode_lib = [
        "/usr/lib/x86_64-linux-gnu/libnvidia-encode.so.1",
        "/usr/lib/libnvidia-encode.so.1",
    ]
    .iter()
    .any(|p| std::path::Path::new(p).exists());
    lines.push(format!(
        "NVENC: ffmpegエンコーダ[{}] nvidia-smi:{} libnvidia-encode:{}",
        if !ff_ok {
            "取得できません（ffmpeg実行失敗）".to_string()
        } else if encoders.is_empty() {
            "なし".to_string()
        } else {
            encoders.join(",")
        },
        if smi_ok && !smi_out.is_empty() {
            smi_out.lines().next().unwrap_or("").trim().to_string()
        } else {
            format!("応答なし（{}）", smi_out.lines().next().unwrap_or("理由不明"))
        },
        if encode_lib { "あり" } else { "なし" }
    ));

    // Wi-Fi
    let (dev_ok, dev_out) = cmd_run(
        "nmcli",
        &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"],
    );
    if !dev_ok {
        lines.push(format!(
            "Wi-Fi: 取得できません（nmcli失敗: {}）",
            dev_out.lines().next().unwrap_or("理由不明")
        ));
    } else {
        let wifi_devs: Vec<Vec<String>> = dev_out
            .lines()
            .map(parse_nmcli_terse)
            .filter(|f| f.len() >= 3 && f[1] == "wifi")
            .collect();
        if wifi_devs.is_empty() {
            lines.push("Wi-Fi: デバイスがありません".into());
        } else {
            for f in wifi_devs {
                let conn = f.get(3).cloned().unwrap_or_default();
                lines.push(format!(
                    "Wi-Fi: {} 状態={}{}",
                    f[0],
                    f[2],
                    if conn.is_empty() || conn == "--" {
                        String::new()
                    } else {
                        format!(" 接続先={conn}")
                    }
                ));
            }
        }
    }

    // suspend capability: logind verdict + kernel states.
    let (bus_ok, bus_out) = cmd_run(
        "busctl",
        &[
            "call",
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "CanSuspend",
        ],
    );
    let can = if bus_ok {
        parse_can_suspend(&bus_out)
            .map(|v| match v.as_str() {
                "yes" => "可".to_string(),
                "na" => "不可（ハードウェア/カーネル未対応）".to_string(),
                other => format!("{other}（要確認）"),
            })
            .unwrap_or_else(|| "取得できません（応答を解釈できません）".into())
    } else {
        format!(
            "取得できません（busctl失敗: {}）",
            bus_out.lines().next().unwrap_or("理由不明")
        )
    };
    let power_state = std::fs::read_to_string("/sys/power/state")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "取得できません".into());
    let mem_sleep = std::fs::read_to_string("/sys/power/mem_sleep")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "取得できません".into());
    lines.push(format!(
        "スリープ: logind判定={can} /sys/power/state=[{power_state}] mem_sleep=[{mem_sleep}]"
    ));

    // audio + IME quick state
    let (vol_ok, vol_out) = cmd_run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]);
    lines.push(format!(
        "音量: {}",
        if vol_ok && !vol_out.is_empty() {
            vol_out.lines().next().unwrap_or("").trim().to_string()
        } else {
            "取得できません（PipeWire未起動？）".to_string()
        }
    ));
    let (im_ok, im_out) = cmd_run("fcitx5-remote", &[]);
    lines.push(format!(
        "日本語入力(fcitx5): {}",
        if im_ok {
            match im_out.trim() {
                "2" => "あ（日本語）".to_string(),
                "1" => "A（直接入力）".to_string(),
                other => format!("状態コード {other}"),
            }
        } else {
            "動いていません（fcitx5-remote応答なし）".to_string()
        }
    ));

    lines.join("\n")
}

/// Real NVENC encode test (5 frames of 320x240 test pattern to
/// the null muxer). Returns a human verdict; never guesses.
fn nvenc_encode_test() -> String {
    let (ok, out) = cmd_run(
        "ffmpeg",
        &[
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=10",
            "-frames:v",
            "5",
            "-c:v",
            "h264_nvenc",
            "-f",
            "null",
            "-",
        ],
    );
    if ok {
        "NVENC実エンコード: 成功（h264_nvencで5フレーム）".into()
    } else {
        format!(
            "NVENC実エンコード: 失敗（{}）",
            out.lines().last().unwrap_or("理由不明")
        )
    }
}

/// Split one `nmcli -t` line. nmcli escapes `:` and `\\` inside
/// fields with a backslash; a plain split(':') mangles SSIDs
/// that contain a colon.
fn parse_nmcli_terse(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(n) => cur.push(n),
                None => cur.push('\\'),
            },
            ':' => {
                fields.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

#[cfg(test)]
mod diag_tests {
    use super::*;

    #[test]
    fn picom_conf_parse() {
        let text = "# comment\nbackend = \"glx\";\nvsync = true;\nshadow = false;\n";
        assert_eq!(picom_conf_value(text, "backend").as_deref(), Some("glx"));
        assert_eq!(picom_conf_value(text, "vsync").as_deref(), Some("true"));
        assert_eq!(picom_conf_value(text, "missing"), None);
    }

    #[test]
    fn nvenc_list_parse() {
        let text = " V..... libx264              libx264 H.264\n V....D h264_nvenc           NVIDIA NVENC H.264\n V....D hevc_nvenc           NVIDIA NVENC hevc\n A..... aac                  AAC\n";
        assert_eq!(nvenc_encoders(text), vec!["h264_nvenc", "hevc_nvenc"]);
        assert!(nvenc_encoders("").is_empty());
    }

    #[test]
    fn can_suspend_parse() {
        assert_eq!(parse_can_suspend("s \"yes\"").as_deref(), Some("yes"));
        assert_eq!(parse_can_suspend("s \"na\"").as_deref(), Some("na"));
        assert_eq!(parse_can_suspend("garbage"), None);
    }

    #[test]
    fn nmcli_terse_escaped_colon() {
        assert_eq!(
            parse_nmcli_terse("*:My\\:SSID:82"),
            vec!["*", "My:SSID", "82"]
        );
        assert_eq!(
            parse_nmcli_terse("wlan0:wifi:connected:Home"),
            vec!["wlan0", "wifi", "connected", "Home"]
        );
        assert_eq!(parse_nmcli_terse("a\\\\b:c"), vec!["a\\b", "c"]);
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
        self.scale_pct = match setting_get("scale_pct").and_then(|s| s.parse::<u32>().ok()) {
            Some(p @ (100 | 125 | 150 | 175 | 200)) => p,
            _ => 100,
        };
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
        self.refresh_display();
        // Verify what the screen actually ended up at; xrandr
        // exiting 0 is not proof the mode stuck.
        let actual = self
            .outputs
            .iter()
            .find(|o| o.name == name)
            .map(|o| (o.current_mode.clone(), o.current_rate().map(str::to_string)));
        let stuck = ok
            && actual
                .as_ref()
                .map(|(m, r)| {
                    m == mode
                        && rate.map(|want| r.as_deref() == Some(want)).unwrap_or(true)
                })
                .unwrap_or(false);
        if stuck {
            let mut save_err = String::new();
            for (k, v) in [
                ("display_output", name),
                ("display_mode", mode),
                ("display_rate", rate.unwrap_or("")),
            ] {
                if let Err(e) = setting_set(k, v) {
                    save_err = e;
                }
            }
            self.status = if save_err.is_empty() {
                match rate {
                    Some(r) => format!("{name} を {mode} @ {r}Hz にしました（次回ログイン後も保持）"),
                    None => format!("{name} を {mode} にしました（次回ログイン後も保持）"),
                }
            } else {
                format!("表示は変更しましたが保存に失敗しました（次回ログインで戻ります）: {save_err}")
            };
        } else {
            // Revert to the previous mode/rate and report whether
            // the revert itself worked.
            let mut revert_note = String::new();
            if let Some((pm, pr)) = &prev {
                if !pm.is_empty() && actual.as_ref().map(|(m, _)| m != pm).unwrap_or(false) {
                    let mut rargs = vec!["--output", name, "--mode", pm.as_str()];
                    if let Some(r) = pr.as_deref() {
                        rargs.push("--rate");
                        rargs.push(r);
                    }
                    let (rok, rout) = cmd_run("xrandr", &rargs);
                    revert_note = if rok {
                        "元の表示に戻しました。".into()
                    } else {
                        format!("元の表示にも戻せませんでした: {rout}。")
                    };
                    self.refresh_display();
                }
            }
            let actual_text = actual
                .map(|(m, r)| format!("{m} @ {}Hz", r.unwrap_or_else(|| "不明".into())))
                .unwrap_or_else(|| "不明".into());
            self.status = format!(
                "失敗しました（現在: {actual_text}）。{revert_note}{}",
                if out.is_empty() { String::new() } else { out }
            );
        }
    }

    fn refresh_network(&mut self) {
        let (dev_ok, dev) = cmd_run(
            "nmcli",
            &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"],
        );
        let (ip_ok, ip) = cmd_run("ip", &["-brief", "address"]);
        self.net_text = format!(
            "デバイス:\n{}\n\nアドレス:\n{}",
            if dev_ok { dev } else { format!("取得できません（nmcli失敗: {dev}）") },
            if ip_ok { ip } else { format!("取得できません（ip失敗: {ip}）") }
        );
    }

    fn refresh_wifi(&mut self) {
        let _ = cmd_run("nmcli", &["device", "wifi", "rescan"]);
        let (ok, text) = cmd_run(
            "nmcli",
            &["-t", "-f", "IN-USE,SSID,SIGNAL", "device", "wifi", "list"],
        );
        self.wifi_list.clear();
        if ok {
            for line in text.lines() {
                let parts = parse_nmcli_terse(line);
                if parts.len() >= 3 && !parts[1].is_empty() {
                    self.wifi_list.push((
                        parts[1].clone(),
                        parts[2].clone(),
                        parts[0] == "*",
                    ));
                }
            }
        }
    }

    /// Connected Wi-Fi device name (for disconnect; the SSID is
    /// not necessarily the connection profile name).
    fn wifi_device(&self) -> Option<String> {
        let (ok, out) = cmd_run(
            "nmcli",
            &["-t", "-f", "DEVICE,TYPE,STATE", "device"],
        );
        if !ok {
            return None;
        }
        out.lines()
            .map(parse_nmcli_terse)
            .find(|f| f.len() >= 3 && f[1] == "wifi" && f[2] == "connected")
            .map(|f| f[0].clone())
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
                                // Xft.dpi drives winit/egui scaling for new windows
                                let dpi = (96.0 * pct as f32 / 100.0) as u32;
                                let xres = home().join(".Xresources");
                                let write_res = std::fs::write(
                                    &xres,
                                    format!("Xft.dpi: {dpi}\n"),
                                );
                                self.status = match write_res {
                                    Err(e) => format!("失敗（.Xresourcesを書けません）: {e}"),
                                    Ok(_) => {
                                        let saved = setting_set("scale_pct", &pct.to_string());
                                        let (ok, out) = cmd_run(
                                            "xrdb",
                                            &["-merge", &xres.to_string_lossy()],
                                        );
                                        match (saved, ok) {
                                            (Ok(_), true) => {
                                                self.scale_pct = pct;
                                                format!("拡大率 {pct}% を保存しました（新しいウィンドウから有効、再ログインで全体に反映）")
                                            }
                                            (Ok(_), false) => {
                                                self.scale_pct = pct;
                                                format!("拡大率 {pct}% を保存しましたが今すぐの反映（xrdb）に失敗しました（再ログインで反映）: {out}")
                                            }
                                            (Err(e), _) => {
                                                format!("保存に失敗しました: {e}")
                                            }
                                        }
                                    }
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
                                // Disconnect the device, not a
                                // profile named after the SSID
                                // (they often differ).
                                let (ok, out) = match self.wifi_device() {
                                    Some(dev) => cmd_run(
                                        "nmcli",
                                        &["device", "disconnect", &dev],
                                    ),
                                    None => (false, "接続中のWi-Fiデバイスが見つかりません".into()),
                                };
                                self.refresh();
                                let still = self
                                    .wifi_list
                                    .iter()
                                    .any(|(s2, _, u)| *u && s2 == ssid);
                                self.status = if ok && !still {
                                    format!("{ssid} を切断しました")
                                } else if ok {
                                    format!("切断コマンドは成功しましたが、まだ接続中と表示されています: {ssid}")
                                } else {
                                    format!("切断に失敗しました: {out}")
                                };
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
                            self.wifi_password.clear();
                            self.refresh();
                            let connected = self
                                .wifi_list
                                .iter()
                                .any(|(s2, _, u)| *u && s2 == &ssid);
                            self.status = if ok && connected {
                                format!("{ssid} に接続しました")
                            } else if ok {
                                format!("接続コマンドは成功しましたが、{ssid} への接続を確認できません（電波/パスワードを確認）")
                            } else {
                                format!("接続失敗: {out}")
                            };
                        }
                        if ui.button("Wi-Fi再スキャン").clicked() {
                            self.refresh_wifi();
                        }
                    });
                }
                2 => {
                    ui.heading("音");
                    let mut v = self.volume;
                    let slider = ui.add(egui::Slider::new(&mut v, 0.0..=1.0).text("音量"));
                    if slider.changed() {
                        self.volume = v;
                    }
                    if slider.drag_stopped() || (slider.changed() && !slider.dragged())
                    {
                        let (ok, out) = cmd_run(
                            "wpctl",
                            &[
                                "set-volume",
                                "@DEFAULT_AUDIO_SINK@",
                                &format!("{v:.2}"),
                            ],
                        );
                        if ok {
                            self.volume = v;
                            if !self.status.is_empty() {
                                self.status.clear();
                            }
                        } else {
                            self.status = format!("音量変更失敗（PipeWire未起動？）: {out}");
                            self.refresh_audio();
                        }
                    }
                    ui.horizontal(|ui| {
                        let label = if self.muted {
                            "ミュート解除"
                        } else {
                            "ミュート"
                        };
                        if ui.button(label).clicked() {
                            let was_muted = self.muted;
                            let (ok, out) = cmd_run(
                                "wpctl",
                                &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
                            );
                            self.refresh_audio();
                            self.status = if ok && self.muted != was_muted {
                                if self.muted { "ミュートしました".into() } else { "ミュートを解除しました".into() }
                            } else if ok {
                                "ミュート状態が変わったことを確認できません".into()
                            } else {
                                format!("ミュート切替に失敗しました（PipeWire未起動？）: {out}")
                            };
                        }
                        if ui.button("テスト音").clicked() {
                            self.status = match launch_result(
                                "speaker-test",
                                &["-t", "sine", "-f", "880", "-l", "1", "-P", "2"],
                            ) {
                                Ok(_) => "テスト音を再生しています（880Hz。音が出ない場合は出力先を確認）".into(),
                                Err(e) => format!("テスト音を再生できません: {e}"),
                            };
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
                                self.refresh_audio();
                                let now_default = self
                                    .sinks
                                    .iter()
                                    .any(|(i2, _, d)| i2 == id && *d);
                                self.status = if ok && now_default {
                                    format!("出力先を {name} にしました")
                                } else if ok {
                                    format!("出力先の変更を確認できません（{name}）")
                                } else {
                                    format!("失敗: {out}")
                                };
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
                            self.status = match set_scheme(i) {
                                Ok(_) => {
                                    self.scheme_idx = i;
                                    apply_theme(ctx, s);
                                    "保存しました（デスクトップとウィンドウ枠は次回ログインから）"
                                        .into()
                                }
                                Err(e) => format!("保存に失敗しました: {e}"),
                            };
                        }
                    }
                    ui.separator();
                    ui.heading("壁紙");
                    for (i, name) in ["藍染グラデーション＋波紋", "グラデーションのみ", "単色"]
                        .iter()
                        .enumerate()
                    {
                        if ui.selectable_label(self.wallpaper == i, *name).clicked() {
                            self.status = match setting_set("wallpaper", &i.to_string()) {
                                Ok(_) => {
                                    self.wallpaper = i;
                                    "壁紙を変更しました（すぐ反映）".into()
                                }
                                Err(e) => format!("保存に失敗しました: {e}"),
                            };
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
                                    self.status = match setting_set("kb_layout", code) {
                                        Ok(_) => format!(
                                            "キーボード配列を {label} にしました（保持されます）"
                                        ),
                                        Err(e) => format!(
                                            "配列は変更しましたが保存に失敗しました（再ログインで戻ります）: {e}"
                                        ),
                                    };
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
                    let slider = ui
                        .add(egui::Slider::new(&mut sp, -1.0..=1.0).text("ポインタ速度"));
                    if slider.changed() {
                        self.mouse_speed = sp;
                    }
                    if slider.drag_stopped() || (slider.changed() && !slider.dragged())
                    {
                        self.mouse_speed = sp;
                        let (applied, failed) = apply_mouse_speed(sp);
                        self.status = match setting_set("mouse_speed", &format!("{sp:.2}")) {
                            Err(e) => format!("保存に失敗しました: {e}"),
                            Ok(_) if applied > 0 && failed == 0 => {
                                format!("マウス速度を保存しました（{applied}台のポインタに適用）")
                            }
                            Ok(_) if applied > 0 => {
                                format!("マウス速度を保存しました（{applied}台に適用、{failed}台は失敗）")
                            }
                            Ok(_) => {
                                "マウス速度を保存しましたが、今のポインタには適用できませんでした（再ログインで適用）".into()
                            }
                        };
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
                                self.refresh_datetime();
                                self.status = if ok && self.tz == tz {
                                    format!("タイムゾーンを {tz} にしました")
                                } else if ok {
                                    format!("変更を確認できません（現在: {}）", self.tz)
                                } else {
                                    format!("失敗: {out}")
                                };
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
                        self.refresh_datetime();
                        self.status = if ok && self.ntp == ntp {
                            if ntp {
                                "NTP同期を有効にしました".into()
                            } else {
                                "NTP同期を無効にしました".into()
                            }
                        } else if ok {
                            "NTP設定の変更を確認できません".into()
                        } else {
                            format!("失敗: {out}")
                        };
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
                            let login_res = crate::login::set_password(&self.new_password);
                            if login_res.starts_with("失敗") {
                                self.status = login_res;
                            } else {
                                // sync system password via helper (stdin)
                                use std::io::Write;
                                let synced = (|| -> Result<(), String> {
                                    let mut child = std::process::Command::new("sudo")
                                        .arg("/usr/local/bin/aios-set-password")
                                        .stdin(std::process::Stdio::piped())
                                        .stdout(std::process::Stdio::piped())
                                        .stderr(std::process::Stdio::piped())
                                        .spawn()
                                        .map_err(|e| format!("同期ヘルパーを起動できません: {e}"))?;
                                    if let Some(mut stdin) = child.stdin.take() {
                                        // helper uses `read -r`, which fails
                                        // on EOF without a trailing newline
                                        writeln!(stdin, "{}", self.new_password)
                                            .map_err(|e| format!("同期ヘルパーへ渡せません: {e}"))?;
                                    }
                                    let out = child
                                        .wait_with_output()
                                        .map_err(|e| e.to_string())?;
                                    if out.status.success() {
                                        Ok(())
                                    } else {
                                        Err(String::from_utf8_lossy(&out.stderr)
                                            .trim()
                                            .to_string())
                                    }
                                })();
                                self.status = match synced {
                                    Ok(_) => {
                                        "パスワードを変更しました（ログイン用とシステム用）".into()
                                    }
                                    Err(e) => format!(
                                        "ログイン用パスワードは変更しましたが、システムパスワードの同期に失敗しました: {e}"
                                    ),
                                };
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
                                let applied = apply_blank(min);
                                self.status = match setting_set("blank_min", &min.to_string()) {
                                    Err(e) => format!("保存に失敗しました: {e}"),
                                    Ok(_) if applied => {
                                        self.blank_min = min;
                                        "保存しました（今すぐ有効）".into()
                                    }
                                    Ok(_) => {
                                        self.blank_min = min;
                                        "保存しましたが今すぐの適用（xset）に失敗しました（再ログインで有効）".into()
                                    }
                                };
                            }
                        }
                    });
                    ui.separator();
                    match self.confirm_power {
                        None => {
                            ui.horizontal(|ui| {
                                if ui.button("スリープ").clicked() {
                                    if let Err(e) =
                                        launch_result("sudo", &["systemctl", "suspend"])
                                    {
                                        self.status = format!("スリープできません: {e}");
                                    }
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
                                    if let Err(e) =
                                        launch_result("sudo", &["systemctl", action])
                                    {
                                        self.status = format!("実行できません: {e}");
                                    }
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
                    ui.label(
                        egui::RichText::new(&self.about_text).monospace().size(12.0),
                    );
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

/// Returns (devices applied, devices failed).
fn apply_mouse_speed(speed: f32) -> (usize, usize) {
    // libinput accel speed on every pointer device xinput lists.
    // Keyboards also appear in the list and reject the property;
    // only count devices that actually have it.
    let (ok, text) = cmd_run("xinput", &["list", "--id-only"]);
    if !ok {
        return (0, 1);
    }
    let (mut applied, mut failed) = (0usize, 0usize);
    for id in text.lines() {
        let id = id.trim();
        if id.is_empty() {
            continue;
        }
        let (has, props) = cmd_run("xinput", &["list-props", id]);
        if !has || !props.contains("libinput Accel Speed") {
            continue;
        }
        let (ok, _) = cmd_run(
            "xinput",
            &[
                "set-prop",
                id,
                "libinput Accel Speed",
                &format!("{speed:.2}"),
            ],
        );
        if ok {
            applied += 1;
        } else {
            failed += 1;
        }
    }
    (applied, failed)
}

fn apply_blank(min: u32) -> bool {
    if min == 0 {
        cmd_run("xset", &["s", "off", "-dpms"]).0
    } else {
        let secs = (min * 60).to_string();
        let a = cmd_run("xset", &["s", &secs, &secs]).0;
        let b = cmd_run("xset", &["dpms", &secs, &secs, &secs]).0;
        a && b
    }
}

pub fn run_settings() -> eframe::Result {
    eframe::run_native(
        "設定",
        options("設定", "creative-settings", 780.0, 560.0),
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
                "カーネル: {kernel}\n{gl_line}\n{nv_line}\n\n実機診断（実測）:\n{}\n\nディスク:\n{disk}",
                diagnostics_text()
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
                kb_layout: match setting_get("kb_layout").as_deref() {
                    Some("us") => "us".into(),
                    _ => "jp".into(),
                },
                mouse_speed: setting_get("mouse_speed")
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| v.is_finite())
                    .map(|v| v.clamp(-1.0, 1.0))
                    .unwrap_or(0.0),
                tz: String::new(),
                ntp: false,
                cur_password: String::new(),
                new_password: String::new(),
                confirm_password: String::new(),
                confirm_power: None,
                blank_min: match setting_get("blank_min")
                    .and_then(|v| v.parse::<u32>().ok())
                {
                    Some(m @ (0 | 5 | 10 | 30)) => m,
                    _ => 0,
                },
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
    saw_done: bool,
}

impl Installer {
    fn refresh(&mut self) {
        self.disks.clear();
        self.selected = None;
        self.understood = false;
        self.confirm_text.clear();
        let (list_ok, text) = cmd_run("sudo", &["/usr/local/bin/aios-install", "list"]);
        if !list_ok {
            self.status = format!("ディスク一覧を取得できません: {text}");
            return;
        }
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
        self.saw_done = false;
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
                            // stderr is not automatically failure
                            // (warnings land there too); the exit
                            // code decides. Log it verbatim.
                            for line in BufReader::new(err).lines().map_while(Result::ok) {
                                let _ = tx2.send(format!("stderr: {line}"));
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
                    self.progress = 1.0;
                    if self.saw_done {
                        self.finished = Some(true);
                        self.status = "インストールが完了しました。USBを抜いて再起動し、UEFIのブートメニューでインストール先ディスクを選んでください".into();
                    } else {
                        // Exit 0 without the DONE marker: do not
                        // claim a verified install.
                        self.finished = Some(false);
                        self.status = "インストーラーは終了しましたが完了マーカー（DONE）を確認できません。対象ディスクの状態を下の記録で確認してください".into();
                    }
                } else if line == "__EXIT_NG__" {
                    self.running = false;
                    if self.finished.is_none() {
                        self.finished = Some(false);
                    }
                } else if let Some(m) = line.strip_prefix("FAILED ") {
                    self.saw_done = false;
                    self.finished = Some(false);
                    self.status = format!("失敗しました: {m}");
                    self.log.push(line);
                } else if line == "DONE" {
                    self.saw_done = true;
                } else {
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
        options("内蔵ディスクへインストール", "creative-installer", 720.0, 640.0),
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
                saw_done: false,
            };
            inst.refresh();
            Ok(Box::new(inst))
        }),
    )
}
