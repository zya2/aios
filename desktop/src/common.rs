//! Shared theme, fonts, launching and trash helpers for the AiOS
//! （藍OS) desktop (internal binary name: creative-desktop).
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const VERSION: &str = "0.3.4";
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

pub fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/creator".into());
    PathBuf::from(home).join(".config/creative")
}

pub fn current_scheme() -> Scheme {
    let idx = std::fs::read_to_string(config_dir().join("scheme"))
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(SCHEMES.len() - 1);
    SCHEMES[idx]
}

pub fn set_scheme(idx: usize) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("scheme"), idx.to_string());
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

pub fn setting_set(key: &str, value: &str) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("settings.conf");
    let mut lines: Vec<String> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with(&format!("{key}=")))
        .map(|l| l.to_string())
        .collect();
    let value = value.replace(['\n', '\r'], " ");
    lines.push(format!("{key}={value}"));
    // Atomic replace so a crash/power cut cannot corrupt settings.
    let tmp = dir.join("settings.conf.tmp");
    if std::fs::write(&tmp, lines.join("\n") + "\n").is_ok() {
        let _ = std::fs::rename(&tmp, &path);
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

/// Returns false when the command could not be started at all,
/// so callers can tell the user instead of silently doing
/// nothing (the file-dialog bug class).
pub fn launch(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

pub fn launch_self(mode: &str, args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        let mut all = vec![mode];
        all.extend_from_slice(args);
        let _ = Command::new(exe)
            .args(&all)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Single-instance launch: if a previous launch of `key` is still
/// running, raise its window (best effort) instead of spawning a
/// second process. Returns true when an existing instance was
/// found. This prevents e.g. Firefox's "already running, but is
/// not responding" profile-lock dialog when the icon is clicked
/// repeatedly while the first window is still starting on a slow
/// (CPU-rendered) desktop, and keeps heavy apps (Kirihari/Kasane)
/// from piling up. A stale pidfile (process gone, or pid reused
/// by something else) is ignored and the app launches normally.
pub fn launch_single(cmd: &str, args: &[&str], key: &str, title_hint: &str) -> bool {
    let pidfile = std::env::temp_dir().join(format!("aios-{key}.pid"));
    if let Ok(text) = std::fs::read_to_string(&pidfile) {
        if let Ok(pid) = text.trim().parse::<u32>() {
            let cmdline = std::fs::read(format!("/proc/{pid}/cmdline"))
                .map(|b| String::from_utf8_lossy(&b).replace('\0', " "))
                .unwrap_or_default();
            let base = cmd.rsplit('/').next().unwrap_or(cmd);
            let arg_ok = args.first().map(|a| cmdline.contains(a)).unwrap_or(true);
            if cmdline.contains(base) && arg_ok {
                // Raise the existing window if it exists yet; if
                // the app is still starting there is no window
                // and this simply does nothing.
                let _ = Command::new("xdotool")
                    .args(["search", "--name", title_hint, "windowactivate"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                return true;
            }
        }
    }
    if let Ok(child) = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        let _ = std::fs::write(&pidfile, child.id().to_string());
    }
    false
}

pub fn launch_self_single(mode: &str, title_hint: &str) -> bool {
    if let Ok(exe) = std::env::current_exe() {
        let exe_s = exe.to_string_lossy().to_string();
        return launch_single(&exe_s, &[mode], &format!("self-{mode}"), title_hint);
    }
    false
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/home/creator".into()))
}

pub fn trash_dir() -> PathBuf {
    home().join(".local/share/Trash")
}

pub fn trash_count() -> usize {
    std::fs::read_dir(trash_dir().join("files"))
        .map(|d| d.count())
        .unwrap_or(0)
}

/// Move a path into the trash (freedesktop layout). Returns Err(message).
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
    let mut dest = files.join(&name);
    let mut n = 1;
    while dest.exists() {
        dest = files.join(format!("{name}.{n}"));
        n += 1;
    }
    let dest_name = dest.file_name().unwrap().to_string_lossy().to_string();
    std::fs::write(
        info.join(format!("{dest_name}.trashinfo")),
        format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            path.display(),
            chrono_like_now()
        ),
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(path, &dest).or_else(|_| {
        // cross-device: copy then remove
        copy_recursive_pub(path, &dest).and_then(|_| {
            if path.is_dir() {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            }
            .map_err(|e| e.to_string())
        })
    })
}

pub fn copy_recursive_pub(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_dir() {
        std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for e in std::fs::read_dir(src).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            copy_recursive_pub(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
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

/// Open a file with the associated application.
pub fn open_path(path: &Path) {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let p = path.to_string_lossy().to_string();
    match ext.as_str() {
        "kirihari" | "vesproj" => { launch("kirihari", &[&p]); },
        "kasane" => { launch("kasane", &[&p]); },
        "txt" | "md" | "rs" | "toml" | "json" | "log" | "sh" | "py" | "c" | "cpp" | "h" => {
            launch_self("editor", &[&p])
        }
        _ => { launch("xdg-open", &[&p]); },
    }
}
