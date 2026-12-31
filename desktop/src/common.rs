//! Shared theme, fonts, launching and trash helpers for the AiOS
//! （藍OS) desktop (internal binary name: creative-desktop).
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const VERSION: &str = "0.3.6";
pub const OS_NAME: &str = "藍OS";
pub const OS_NAME_EN: &str = "AiOS";

#[derive(Clone, Copy, PartialEq)]
pub struct Scheme {
    pub name: &'static str,
    pub desktop: egui::Color32,
    pub desktop2: egui::Color32,
    pub panel: egui::Color32,
    pub panel_dark: egui::Color32,
    pub bevel_light: egui::Color32,
    pub bevel_dark: egui::Color32,
    pub title_active: egui::Color32,
    pub title_inactive: egui::Color32,
    pub accent: egui::Color32,
    pub text: egui::Color32,
}

pub const SCHEMES: &[Scheme] = &[
    Scheme {
        name: "藍染 (Aizome)",
        desktop: egui::Color32::from_rgb(0x2f, 0x6d, 0x6e),
        desktop2: egui::Color32::from_rgb(0x1d, 0x47, 0x52),
        panel: egui::Color32::from_rgb(0x9a, 0xa7, 0xb4),
        panel_dark: egui::Color32::from_rgb(0x77, 0x86, 0x94),
        bevel_light: egui::Color32::from_rgb(0xd9, 0xe2, 0xea),
        bevel_dark: egui::Color32::from_rgb(0x39, 0x44, 0x4f),
        title_active: egui::Color32::from_rgb(0x5d, 0x4a, 0x8a),
        title_inactive: egui::Color32::from_rgb(0x6e, 0x7a, 0x86),
        accent: egui::Color32::from_rgb(0x7a, 0x5c, 0xb8),
        text: egui::Color32::from_rgb(0x14, 0x18, 0x1e),
    },
    Scheme {
        name: "Teal Workstation",
        desktop: egui::Color32::from_rgb(0x17, 0x5c, 0x5e),
        desktop2: egui::Color32::from_rgb(0x0d, 0x3a, 0x42),
        panel: egui::Color32::from_rgb(0x8f, 0xa8, 0xa4),
        panel_dark: egui::Color32::from_rgb(0x6b, 0x84, 0x80),
        bevel_light: egui::Color32::from_rgb(0xd2, 0xe4, 0xdf),
        bevel_dark: egui::Color32::from_rgb(0x2e, 0x42, 0x40),
        title_active: egui::Color32::from_rgb(0x14, 0x6e, 0x6a),
        title_inactive: egui::Color32::from_rgb(0x64, 0x76, 0x72),
        accent: egui::Color32::from_rgb(0x18, 0x9a, 0x8c),
        text: egui::Color32::from_rgb(0x10, 0x1a, 0x18),
    },
    Scheme {
        name: "Graphite",
        desktop: egui::Color32::from_rgb(0x3a, 0x3f, 0x47),
        desktop2: egui::Color32::from_rgb(0x22, 0x25, 0x2c),
        panel: egui::Color32::from_rgb(0xa3, 0xa6, 0xab),
        panel_dark: egui::Color32::from_rgb(0x7d, 0x80, 0x85),
        bevel_light: egui::Color32::from_rgb(0xe2, 0xe4, 0xe8),
        bevel_dark: egui::Color32::from_rgb(0x33, 0x36, 0x3c),
        title_active: egui::Color32::from_rgb(0x3f, 0x4a, 0x5c),
        title_inactive: egui::Color32::from_rgb(0x70, 0x73, 0x78),
        accent: egui::Color32::from_rgb(0x5c, 0x7c, 0xb8),
        text: egui::Color32::from_rgb(0x16, 0x18, 0x1c),
    },
];

pub fn home() -> PathBuf {
    match std::env::var("HOME") {
        Ok(h) if !h.trim().is_empty() => PathBuf::from(h),
        _ => PathBuf::from("/home/creator"),
    }
}

pub fn config_dir() -> PathBuf {
    home().join(".config/creative")
}

pub fn current_scheme() -> Scheme {
    let idx = std::fs::read_to_string(config_dir().join("scheme"))
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(SCHEMES.len() - 1);
    SCHEMES[idx]
}

pub fn set_scheme(idx: usize) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("scheme");
    let tmp = dir.join("scheme.tmp");
    std::fs::write(&tmp, idx.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    // Read back: only claim success when the value on disk matches.
    match std::fs::read_to_string(&path) {
        Ok(v) if v.trim() == idx.to_string() => Ok(()),
        Ok(v) => Err(format!("保存した値を確認できません（読み戻し: {}）", v.trim())),
        Err(e) => Err(format!("保存後に読み戻せません: {e}")),
    }
}

/// Simple key=value settings store (~/.config/creative/settings.conf),
/// shared by the settings app and the session apply script.
pub fn parse_setting(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

pub fn setting_get(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(config_dir().join("settings.conf")).ok()?;
    parse_setting(&text, key)
}

/// Pure transform behind setting_set: drop every existing line for
/// `key` (including hand-edited `key = value` spellings, which the
/// old prefix filter missed and left shadowing the new value),
/// keep all other lines verbatim (even broken ones), append the
/// new line.
pub fn update_settings_text(text: &str, key: &str, value: &str) -> String {
    let value = value.replace(['\n', '\r'], " ");
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| match l.split_once('=') {
            Some((k, _)) => k.trim() != key,
            None => true,
        })
        .map(|l| l.to_string())
        .collect();
    lines.push(format!("{key}={value}"));
    lines.join("\n") + "\n"
}

pub fn setting_set(key: &str, value: &str) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("settings.conf");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let tmp = dir.join("settings.conf.tmp");
    std::fs::write(&tmp, update_settings_text(&text, key, value))
        .map_err(|e| e.to_string())?;
    // Atomic replace so a crash/power cut cannot corrupt settings.
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    match setting_get(key) {
        Some(v) if v == value.replace(['\n', '\r'], " ").trim() => Ok(()),
        Some(v) => Err(format!("保存した値を確認できません（読み戻し: {v}）")),
        None => Err("保存後に設定を読み戻せません".into()),
    }
}

/// Wallpaper style: 0 = gradient+ripples (default), 1 = gradient only,
/// 2 = solid scheme colour. Chosen in Settings > 外観, read by the shell.
pub fn wallpaper_style() -> usize {
    setting_get("wallpaper")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
        .min(2)
}

/// Install Japanese font (Noto Sans CJK from the OS image) into egui.
pub fn setup_fonts(ctx: &egui::Context) {
    let candidates = [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJKjp-Regular.otf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "noto-cjk".to_owned(),
                egui::FontData::from_owned(bytes).into(),
            );
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "noto-cjk".to_owned());
            }
            ctx.set_fonts(fonts);
            return;
        }
    }
}

/// Motif-flavoured bevel panel style for egui widgets.
pub fn apply_theme(ctx: &egui::Context, scheme: &Scheme) {
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = false;
    style.visuals.panel_fill = scheme.panel;
    style.visuals.window_fill = scheme.panel;
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(0xf4, 0xf6, 0xf8);
    style.visuals.faint_bg_color = scheme.panel_dark;
    style.visuals.override_text_color = Some(scheme.text);
    style.visuals.widgets.noninteractive.bg_fill = scheme.panel;
    style.visuals.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(1.0, scheme.bevel_dark);
    style.visuals.widgets.inactive.bg_fill = scheme.panel;
    style.visuals.widgets.inactive.weak_bg_fill = scheme.panel;
    style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, scheme.bevel_dark);
    style.visuals.widgets.hovered.bg_fill = scheme.bevel_light;
    style.visuals.widgets.hovered.weak_bg_fill = scheme.bevel_light;
    style.visuals.widgets.active.bg_fill = scheme.accent;
    style.visuals.widgets.active.weak_bg_fill = scheme.accent;
    style.visuals.selection.bg_fill = scheme.accent;
    style.visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    for w in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        w.rounding = egui::Rounding::ZERO;
        w.fg_stroke = egui::Stroke::new(1.0, scheme.text);
    }
    style.visuals.window_rounding = egui::Rounding::ZERO;
    style.visuals.menu_rounding = egui::Rounding::ZERO;
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    ctx.set_style(style);
}

/// Draw a raised bevel rectangle (light top/left, dark bottom/right).
pub fn bevel(painter: &egui::Painter, rect: egui::Rect, fill: egui::Color32, scheme: &Scheme) {
    painter.rect_filled(rect, 0.0, fill);
    let l = scheme.bevel_light;
    let d = scheme.bevel_dark;
    painter.line_segment([rect.left_top(), rect.right_top()], egui::Stroke::new(1.5, l));
    painter.line_segment([rect.left_top(), rect.left_bottom()], egui::Stroke::new(1.5, l));
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(1.5, d),
    );
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        egui::Stroke::new(1.5, d),
    );
}

/// AiOS logo, drawn as vectors: an isometric cube (workstation) in
/// indigo-dye shades with a white disc + 藍 glyph at the centre vertex.
/// Original artwork (see scripts/make-logo.py / assets/aios-logo.svg);
/// not derived from any SGI/IRIX asset. `r` is the hexagon radius.
pub fn draw_logo(painter: &egui::Painter, center: egui::Pos2, r: f32) {
    let pt = |deg: f32| {
        let a = deg.to_radians();
        egui::pos2(center.x + r * a.cos(), center.y + r * a.sin())
    };
    // hexagon vertices from top, clockwise
    let p: Vec<egui::Pos2> = (0..6).map(|i| pt(60.0 * i as f32 - 90.0)).collect();
    let top = egui::Color32::from_rgb(0x7a, 0x5c, 0xb8);
    let left = egui::Color32::from_rgb(0x1d, 0x4e, 0x6e);
    let right = egui::Color32::from_rgb(0x3b, 0x2a, 0x6e);
    let ink = egui::Color32::from_rgb(0x1b, 0x2a, 0x6b);
    let face = |pts: Vec<egui::Pos2>, col: egui::Color32| {
        painter.add(egui::Shape::convex_polygon(
            pts,
            col,
            egui::Stroke::NONE,
        ));
    };
    face(vec![p[0], p[1], center, p[5]], top);
    face(vec![p[5], center, p[3], p[4]], left);
    face(vec![center, p[1], p[2], p[3]], right);
    painter.add(egui::Shape::closed_line(
        p.clone(),
        egui::Stroke::new((r * 0.045).max(1.5), egui::Color32::from_rgb(0xf0, 0xf4, 0xf8)),
    ));
    let dr = r * 0.46;
    painter.circle_filled(center, dr, egui::Color32::from_rgb(0xf5, 0xf7, 0xfa));
    painter.circle_stroke(center, dr, egui::Stroke::new((r * 0.03).max(1.0), ink));
    if r >= 18.0 {
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            "藍",
            egui::FontId::proportional(dr * 1.35),
            ink,
        );
    }
}

/// Deep teal -> indigo/purple vertical gradient with faint dye-vat
/// ripple rings in the lower right. Shared by login and desktop so
/// the session looks like one machine, not two programs.
pub fn paint_backdrop(painter: &egui::Painter, rect: egui::Rect) {
    paint_backdrop_style(painter, rect, 0, None);
}

pub fn paint_backdrop_style(
    painter: &egui::Painter,
    rect: egui::Rect,
    style: usize,
    scheme: Option<&Scheme>,
) {
    if style == 2 {
        let col = scheme
            .map(|s| s.desktop2)
            .unwrap_or(egui::Color32::from_rgb(0x1d, 0x47, 0x52));
        painter.rect_filled(rect, 0.0, col);
        return;
    }
    let bands = 64;
    let (c0, c1) = ((13.0, 43.0, 58.0), (36.0, 26.0, 77.0));
    for i in 0..bands {
        let t = i as f32 / bands as f32;
        let col = egui::Color32::from_rgb(
            (c0.0 + (c1.0 - c0.0) * t) as u8,
            (c0.1 + (c1.1 - c0.1) * t) as u8,
            (c0.2 + (c1.2 - c0.2) * t) as u8,
        );
        let y0 = rect.top() + rect.height() * i as f32 / bands as f32;
        let y1 = rect.top() + rect.height() * (i + 1) as f32 / bands as f32;
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), y0),
                egui::pos2(rect.right(), y1 + 1.0),
            ),
            0.0,
            col,
        );
    }
    if style != 0 {
        return;
    }
    // dye-vat ripples, lower right, very faint
    let c = egui::pos2(
        rect.right() - rect.width() * 0.10,
        rect.bottom() - rect.height() * 0.06,
    );
    for i in 1..=5 {
        painter.circle_stroke(
            c,
            i as f32 * rect.height() * 0.085,
            egui::Stroke::new(
                1.5,
                egui::Color32::from_rgba_unmultiplied(160, 190, 230, 16),
            ),
        );
    }
}

/// Start a command, reporting *why* it failed to start.
pub fn launch_result(cmd: &str, args: &[&str]) -> Result<(), String> {
    Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{cmd} を起動できません: {e}"))
}

pub fn launch_self(mode: &str, args: &[&str]) -> bool {
    launch_self_result(mode, args).is_ok()
}

pub fn launch_self_result(mode: &str, args: &[&str]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut all = vec![mode];
    all.extend_from_slice(args);
    Command::new(exe)
        .args(&all)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("起動できません: {e}"))
}

/// Outcome of a single-instance launch. Callers must not claim
/// "starting…" when the spawn itself failed (v0.3.4 did: a
/// missing binary looked exactly like a slow start).
#[derive(Debug, Clone, PartialEq)]
pub enum LaunchOutcome {
    /// An existing instance was found; `raised` says whether its
    /// window was actually found and asked to come to front.
    /// When false the app is probably still starting and a
    /// background retry will raise the window once it appears.
    Existing { raised: bool },
    Started,
    Failed(String),
}

impl LaunchOutcome {
    pub fn status_for(&self, name: &str) -> String {
        match self {
            LaunchOutcome::Existing { raised: true } => {
                format!("{name}は起動中です（前面に出しました）")
            }
            LaunchOutcome::Existing { raised: false } => {
                format!("{name}は起動中です（ウィンドウが出たら前面に出します）")
            }
            LaunchOutcome::Started => {
                format!("{name}を起動しています…少しお待ちください")
            }
            LaunchOutcome::Failed(e) => format!("{name}を起動できませんでした: {e}"),
        }
    }
}

/// Single-instance launch: if a previous launch of `key` is still
/// running, raise its window instead of spawning a second
/// process. Raising matches the window by WM_CLASS substring
/// (`class_hint`, case-insensitive) or _NET_WM_PID — never by
/// title, which changes with the open page/file (Firefox was
/// the visible failure). This prevents Firefox's "already
/// running, but is not responding" profile-lock dialog when the
/// icon is clicked repeatedly while the first window is still
/// starting on a slow desktop, and keeps heavy apps
/// (Kirihari/Kasane) from piling up. A stale pidfile (process
/// gone, or pid reused by something else) is ignored and the
/// app launches normally.
pub fn launch_single(
    cmd: &str,
    args: &[&str],
    key: &str,
    class_hint: &str,
    exact_title: Option<&str>,
) -> LaunchOutcome {
    let pidfile = std::env::temp_dir().join(format!("aios-{key}.pid"));
    if let Ok(text) = std::fs::read_to_string(&pidfile) {
        if let Ok(pid) = text.trim().parse::<u32>() {
            let cmdline = std::fs::read(format!("/proc/{pid}/cmdline"))
                .map(|b| String::from_utf8_lossy(&b).replace('\0', " "))
                .unwrap_or_default();
            let base = cmd.rsplit('/').next().unwrap_or(cmd);
            let arg_ok = args.first().map(|a| cmdline.contains(a)).unwrap_or(true);
            if cmdline.contains(base) && arg_ok {
                let raised =
                    crate::wm::activate_match(class_hint, Some(pid), exact_title);
                if !raised {
                    // Still starting (no window yet): keep trying
                    // for a while so the window comes to front
                    // when it finally appears.
                    let class_hint = class_hint.to_string();
                    let exact_title = exact_title.map(|t| t.to_string());
                    std::thread::spawn(move || {
                        for _ in 0..40 {
                            std::thread::sleep(std::time::Duration::from_millis(500));
                            if crate::wm::activate_match(
                                &class_hint,
                                Some(pid),
                                exact_title.as_deref(),
                            ) {
                                break;
                            }
                        }
                    });
                }
                return LaunchOutcome::Existing { raised };
            }
        }
    }
    // The pidfile may be stale even though the app is running:
    // firefox-esr forks and the recorded pid exits while the
    // browser stays up. If a window with the class exists,
    // raise it instead of spawning a second process (which is
    // what produced the profile-lock dialog).
    if crate::wm::activate_match(class_hint, None, exact_title) {
        return LaunchOutcome::Existing { raised: true };
    }
    match Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => {
            let _ = std::fs::write(&pidfile, child.id().to_string());
            LaunchOutcome::Started
        }
        Err(e) => LaunchOutcome::Failed(e.to_string()),
    }
}

/// Single-instance for AiOS's own apps. Their WM_CLASS is the
/// binary name for every window, so matching is by pid, with
/// the app's fixed window title as fallback.
pub fn launch_self_single(mode: &str, exact_title: &str) -> LaunchOutcome {
    match std::env::current_exe() {
        Ok(exe) => {
            let exe_s = exe.to_string_lossy().to_string();
            launch_single(
                &exe_s,
                &[mode],
                &format!("self-{mode}"),
                "",
                Some(exact_title),
            )
        }
        Err(e) => LaunchOutcome::Failed(e.to_string()),
    }
}

pub fn trash_dir() -> PathBuf {
    home().join(".local/share/Trash")
}

pub fn trash_count() -> usize {
    std::fs::read_dir(trash_dir().join("files"))
        .map(|d| d.count())
        .unwrap_or(0)
}

/// First free `name`, `name (1)`, `name (2)`… inside `dir`
/// (extension preserved). Used where refusing would lose work:
/// trash, restore, drag-and-drop import.
pub fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    // Dotfiles (".bashrc") have no stem/extension split in Path;
    // file_stem gives ".bashrc" and extension None, which is fine.
    let mut n = 1;
    loop {
        let cand = dir.join(format!("{stem} ({n}){ext}"));
        if !cand.exists() {
            return cand;
        }
        n += 1;
    }
}

/// Copy a file/dir/symlink tree. Symlinks are copied as symlinks
/// (following them recursed forever on a link cycle and copied
/// data the user never pointed at). On error the caller decides
/// what to do with the partial destination; see copy_into().
pub fn copy_recursive_pub(src: &Path, dst: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(src).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, dst).map_err(|e| e.to_string())?;
        #[cfg(not(unix))]
        std::fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if meta.is_dir() {
        std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for e in std::fs::read_dir(src).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            copy_recursive_pub(&e.path(), &dst.join(e.file_name()))?;
        }
        // Preserve directory permissions (best effort: contents
        // are already copied, failing the whole copy for the
        // mode bits would misreport a usable result).
        let _ = std::fs::set_permissions(dst, meta.permissions());
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
    }
}

fn remove_path(path: &Path) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
    .map_err(|e| e.to_string())
}

/// Copy `src` to the exact path `dest` (which must not exist).
/// Copies into a temporary sibling first and renames into place,
/// so a failed copy never leaves a half-copied tree that looks
/// like a successful one.
pub fn copy_to(src: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        return Err("同じ名前が既にあります（上書きしません）".into());
    }
    let parent = dest.parent().ok_or("コピー先のフォルダがありません")?;
    let tmp = unique_dest(parent, ".aios-copy-partial");
    let result = copy_recursive_pub(src, &tmp).and_then(|_| {
        std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
    });
    if let Err(e) = result {
        let _ = remove_path(&tmp);
        return Err(e);
    }
    if !dest.exists() {
        return Err("コピー後にコピー先を確認できません".into());
    }
    Ok(())
}

/// Move `src` to the exact path `dest` (which must not exist).
/// Same-filesystem rename first; cross-device falls back to
/// copy-then-delete and reports honestly if the delete half
/// fails (both copies then exist — that is a partial success,
/// not a success).
pub fn move_to(src: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        return Err("同じ名前が既にあります（上書きしません）".into());
    }
    if std::fs::rename(src, dest).is_ok() {
        return if dest.exists() && !src.exists() {
            Ok(())
        } else {
            Err("移動後の状態を確認できません".into())
        };
    }
    copy_to(src, dest)?;
    match remove_path(src) {
        Ok(_) => Ok(()),
        Err(e) => Err(format!(
            "コピーはできましたが元の削除に失敗しました（両方にあります）: {e}"
        )),
    }
}

/// Move a path into the trash (freedesktop layout). The
/// .trashinfo is removed again if the move fails, so the trash
/// never lists an item that is not there.
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    let files = trash_dir().join("files");
    let info = trash_dir().join("info");
    std::fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&info).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .ok_or("名前がありません")?
        .to_string_lossy()
        .to_string();
    let dest = unique_dest(&files, &name);
    let dest_name = dest
        .file_name()
        .ok_or("ゴミ箱内の名前を決められません")?
        .to_string_lossy()
        .to_string();
    let info_path = info.join(format!("{dest_name}.trashinfo"));
    std::fs::write(
        &info_path,
        format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            path.display(),
            chrono_like_now()
        ),
    )
    .map_err(|e| e.to_string())?;
    match move_to(path, &dest) {
        Ok(_) => Ok(()),
        Err(e) => {
            // If the copy half landed in the trash, keep the
            // info file (the item really is in the trash now);
            // otherwise clean it up.
            if !dest.exists() {
                let _ = std::fs::remove_file(&info_path);
            }
            Err(e)
        }
    }
}

pub fn chrono_like_now() -> String {
    // Seconds since epoch formatted without external crates (UTC, ISO-ish).
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, mo, d, h, mi, s) = civil_from_unix(secs + 9 * 3600); // JST
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
}

pub fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = ((rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32);
    // Howard Hinnant's civil_from_days
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d, h, mi, s)
}

/// Local time string honouring /etc/localtime (timezone setting).
/// Falls back to JST arithmetic if `date` is unavailable.
pub fn now_local_string() -> String {
    if let Ok(out) = Command::new("date").arg("+%Y/%m/%d %H:%M").output() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    now_jst_string()
}

pub fn now_jst_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, mo, d, h, mi, _s) = civil_from_unix(secs + 9 * 3600);
    format!("{y}/{mo:02}/{d:02} {h:02}:{mi:02}")
}

/// Open a file with the associated application. Returns Err
/// when the handler could not even be started, so the file
/// manager can say so instead of appearing to ignore the click.
pub fn open_path(path: &Path) -> Result<(), String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let p = path.to_string_lossy().to_string();
    match ext.as_str() {
        "kirihari" | "vesproj" => launch_result("kirihari", &[&p]),
        "kasane" => launch_result("kasane", &[&p]),
        "txt" | "md" | "rs" | "toml" | "json" | "log" | "sh" | "py" | "c" | "cpp" | "h" => {
            launch_self_result("editor", &[&p])
        }
        _ => launch_result("xdg-open", &[&p]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_update_dedups_spaced_key() {
        let text = "wallpaper=2\nkb_layout = us \nbroken line\nwallpaper = 1\n";
        let out = update_settings_text(text, "wallpaper", "0");
        assert_eq!(parse_setting(&out, "wallpaper").as_deref(), Some("0"));
        assert_eq!(out.matches("wallpaper").count(), 1);
        // other lines, including broken ones, survive verbatim
        assert!(out.contains("kb_layout = us"));
        assert!(out.contains("broken line"));
        let out2 = update_settings_text(&out, "kb_layout", "jp");
        assert_eq!(parse_setting(&out2, "kb_layout").as_deref(), Some("jp"));
        assert_eq!(out2.matches("kb_layout").count(), 1);
    }

    #[test]
    fn unique_dest_names() {
        let dir = std::env::temp_dir().join(format!("aios-uniq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_dest(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        assert_eq!(unique_dest(&dir, "a.txt"), dir.join("a (1).txt"));
        std::fs::write(dir.join("a (1).txt"), "x").unwrap();
        assert_eq!(unique_dest(&dir, "a.txt"), dir.join("a (2).txt"));
        std::fs::write(dir.join("noext"), "x").unwrap();
        assert_eq!(unique_dest(&dir, "noext"), dir.join("noext (1)"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_move_and_symlink_cycle() {
        let base = std::env::temp_dir().join(format!("aios-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/f.txt"), "hello").unwrap();
        // symlink cycle: must be copied as a link, not followed
        #[cfg(unix)]
        std::os::unix::fs::symlink("..", src.join("sub/loop")).unwrap();
        let dest = base.join("dest");
        copy_to(&src, &dest).unwrap();
        assert_eq!(
            std::fs::read_to_string(dest.join("sub/f.txt")).unwrap(),
            "hello"
        );
        #[cfg(unix)]
        assert!(std::fs::symlink_metadata(dest.join("sub/loop"))
            .unwrap()
            .file_type()
            .is_symlink());
        // copy onto existing dest is refused, dest untouched
        assert!(copy_to(&src, &dest).is_err());
        // move: source gone, dest present
        let moved = base.join("moved");
        move_to(&dest, &moved).unwrap();
        assert!(!dest.exists() && moved.join("sub/f.txt").exists());
        // failed copy leaves no partial dest behind
        let bad = base.join("bad-dest");
        assert!(copy_to(&base.join("does-not-exist"), &bad).is_err());
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
