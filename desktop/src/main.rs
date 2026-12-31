//! AiOS （藍OS) desktop environment, written from scratch
//! (internal binary name: creative-desktop). Multi-call binary:
//!   session | login | shell | wm | fm [dir] | editor [file] | monitor |
//!   settings | gpudemo | screenshot | desk <0-3>
mod apps;
mod common;
mod gpudemo;
mod login;
mod wm;

use common::*;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- shell
struct Shell {
    menu: Option<&'static str>,
    show_desks_overview: bool,
    status: String,
    status_at: Instant,
    desk: usize,
    last_poll: Instant,
    /// fcitx5 state: 0 = not running, 1 = direct (A), 2 = Japanese （あ)
    im_state: i32,
    clock: String,
    wallpaper: usize,
}

impl Shell {
    fn set_status(&mut self, s: String) {
        self.status = s;
        self.status_at = Instant::now();
    }
}

fn icon_button(
    ui: &mut egui::Ui,
    glyph: &str,
    label: &str,
    scheme: &Scheme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(96.0, 88.0), egui::Sense::click());
    let painter = ui.painter().clone();
    if resp.hovered() {
        bevel(
            &painter,
            rect,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36),
            scheme,
        );
    }
    painter.text(
        rect.center_top() + egui::vec2(0.0, 30.0),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(42.0),
        egui::Color32::WHITE,
    );
    painter.text(
        rect.center_bottom() - egui::vec2(0.0, 13.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(13.0),
        egui::Color32::WHITE,
    );
    resp
}

impl eframe::App for Shell {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if self.last_poll.elapsed() > Duration::from_millis(800) {
            self.desk = wm::get_desk_property();
            self.im_state = std::process::Command::new("fcitx5-remote")
                .output()
                .ok()
                .and_then(|o| {
                    String::from_utf8_lossy(&o.stdout).trim().parse().ok()
                })
                .unwrap_or(0);
            self.clock = now_local_string();
            self.wallpaper = wallpaper_style();
            self.last_poll = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_millis(800));
        let scheme = current_scheme();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(scheme.desktop))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                paint_backdrop_style(&painter, rect, self.wallpaper, Some(&scheme));
                // faint logo watermark, lower-left of centre
                draw_logo(
                    &painter,
                    egui::pos2(rect.center().x, rect.center().y + rect.height() * 0.16),
                    rect.height() * 0.11,
                );

                // ---- desktop icons (right column)
                let icons: [(&str, &str, &str); 7] = [
                    ("🎬", "Kirihari", "kirihari"),
                    ("🎞", "Kasane", "kasane"),
                    ("🏠", "ホーム", "fm"),
                    ("🌐", "ブラウザ", "browser"),
                    (">_","端末","terminal"),
                    ("📊", "モニタ", "monitor"),
                    ("🗑", "ゴミ箱", "trash"),
                ];
                let mut icon_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            egui::pos2(rect.right() - 116.0, rect.top() + 18.0),
                            egui::vec2(104.0, rect.height() - 120.0),
                        ))
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                for (glyph, label, action) in icons {
                    let shown = if action == "trash" {
                        format!("ゴミ箱 ({})", trash_count())
                    } else {
                        label.to_string()
                    };
                    if icon_button(&mut icon_ui, glyph, &shown, &scheme).clicked() {
                        match action {
                            "kirihari" => { if launch_single("kirihari", &[], "kirihari", "Kirihari") { self.set_status("Kirihariは起動中です".into()); } else { self.set_status("Kirihariを起動しています…少しお待ちください".into()); } }
                            "kasane" => { if launch_single("kasane", &[], "kasane", "Kasane") { self.set_status("Kasaneは起動中です".into()); } else { self.set_status("Kasaneを起動しています…少しお待ちください".into()); } }
                            "fm" => launch_self("fm", &[]),
                            "browser" => { if launch_single("firefox-esr", &[], "browser", "Firefox") { self.set_status("ブラウザは起動中です（前面に出します）".into()); } else { self.set_status("ブラウザを起動しています…少しお待ちください".into()); } }
                            "terminal" => { launch("alacritty", &[]); },
                            "monitor" => { launch_self_single("monitor", "モニタ"); }
                            "trash" => launch_self("fm", &["--trash"]),
                            _ => {}
                        }
                    }
                }

                // ---- Toolchest (top-left)
                let chest = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 14.0, rect.top() + 14.0),
                    egui::vec2(196.0, 0.0),
                );
                let mut chest_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            chest.min,
                            egui::vec2(196.0, 420.0),
                        ))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                // header drawn manually then buttons below via frame
                egui::Frame::none()
                    .fill(scheme.panel)
                    .stroke(egui::Stroke::new(1.5, scheme.bevel_dark))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(&mut chest_ui, |ui| {
                        ui.set_width(182.0);
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(
                                egui::vec2(30.0, 30.0),
                                egui::Sense::hover(),
                            );
                            draw_logo(ui.painter(), r.center(), 14.0);
                            ui.label(
                                egui::RichText::new(format!("{OS_NAME} Toolchest"))
                                    .strong()
                                    .size(16.0)
                                    .color(scheme.title_active),
                            );
                        });
                        ui.separator();
                        for menu in ["デスクトップ", "アプリ", "システム"] {
                            let open = self.menu == Some(menu);
                            if ui
                                .add(
                                    egui::Button::new(format!(
                                        "{} {}",
                                        if open { "v" } else { ">" },
                                        menu
                                    ))
                                    .min_size(egui::vec2(182.0, 28.0)),
                                )
                                .clicked()
                            {
                                self.menu = if open { None } else { Some(menu) };
                            }
                            if open {
                                let items: &[(&str, &str)] = match menu {
                                    "デスクトップ" => &[
                                        ("ファイルマネージャ", "fm"),
                                        ("Desks 一覧", "desks"),
                                        ("スクリーンショット", "shot"),
                                        ("設定", "settings"),
                                    ],
                                    "アプリ" => &[
                                        ("Kirihari（動画編集）", "kirihari"),
                                        ("Kasane（モーショングラフィックス）", "kasane"),
                                        ("ブラウザ", "browser"),
                                        ("端末", "terminal"),
                                        ("テキストエディタ", "editor"),
                                        ("システム/GPUモニタ", "monitor"),
                                        ("GPUデモ", "gpudemo"),
                                    ],
                                    _ => &[
                                        ("設定", "settings"),
                                        ("内蔵ディスクへインストール", "installer"),
                                        ("ログアウト", "logout"),
                                        ("スリープ", "suspend"),
                                        ("再起動", "reboot"),
                                        ("電源を切る", "poweroff"),
                                    ],
                                };
                                for (label, action) in items {
                                    if ui
                                        .add(
                                            egui::Button::new(*label)
                                                .min_size(egui::vec2(182.0, 26.0)),
                                        )
                                        .clicked()
                                    {
                                        match *action {
                                            "fm" => launch_self("fm", &[]),
                                            "desks" => self.show_desks_overview = true,
                                            "shot" => match wm::screenshot() {
                                                Ok(p) => {
                                                    self.set_status(format!("保存: {p}"))
                                                }
                                                Err(e) => {
                                                    self.set_status(format!("失敗: {e}"))
                                                }
                                            },
                                            "settings" => { launch_self_single("settings", "設定"); }
                                            "installer" => { launch_self_single("installer", "インストール"); }
                                            "kirihari" => { if launch_single("kirihari", &[], "kirihari", "Kirihari") { self.set_status("Kirihariは起動中です".into()); } else { self.set_status("Kirihariを起動しています…少しお待ちください".into()); } }
                                            "kasane" => { if launch_single("kasane", &[], "kasane", "Kasane") { self.set_status("Kasaneは起動中です".into()); } else { self.set_status("Kasaneを起動しています…少しお待ちください".into()); } }
                                            "browser" => { if launch_single("firefox-esr", &[], "browser", "Firefox") { self.set_status("ブラウザは起動中です（前面に出します）".into()); } else { self.set_status("ブラウザを起動しています…少しお待ちください".into()); } }
                                            "terminal" => { launch("alacritty", &[]); },
                                            "editor" => launch_self("editor", &[]),
                                            "monitor" => { launch_self_single("monitor", "モニタ"); }
                                            "gpudemo" => { launch_self_single("gpudemo", "GPUデモ"); }
                                            "logout" => {
                                                ctx.send_viewport_cmd(
                                                    egui::ViewportCommand::Close,
                                                );
                                            }
                                            "suspend" => {
                                                launch("sudo", &["systemctl", "suspend"]);
                                            }
                                            "reboot" => {
                                                launch("sudo", &["systemctl", "reboot"]);
                                            }
                                            "poweroff" => {
                                                launch("sudo", &["systemctl", "poweroff"]);
                                            }
                                            _ => {}
                                        }
                                        self.menu = None;
                                    }
                                }
                            }
                        }
                    });

                // ---- Desks bar (bottom-left) + clock (bottom-right)
                let bar = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 14.0, rect.bottom() - 58.0),
                    egui::vec2(420.0, 44.0),
                );
                bevel(&painter, bar, scheme.panel, &scheme);
                let mut bar_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(bar.shrink(6.0))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                bar_ui.label("Desks");
                for d in 0..4 {
                    let label = format!("{}", d + 1);
                    let btn = egui::Button::new(label).min_size(egui::vec2(40.0, 30.0));
                    let btn = if d == self.desk {
                        btn.fill(scheme.accent)
                    } else {
                        btn
                    };
                    if bar_ui.add(btn).clicked() {
                        wm::set_desk_property(d);
                        self.desk = d;
                    }
                }
                if bar_ui.button("一覧").clicked() {
                    self.show_desks_overview = !self.show_desks_overview;
                }
                bar_ui.separator();
                // Japanese input indicator/toggle (fcitx5 + mozc).
                // Click toggles the same as Ctrl+Space; label shows state.
                let (im_label, im_fill) = match self.im_state {
                    2 => ("あ", scheme.accent),
                    1 => ("A", scheme.panel_dark),
                    _ => ("あ?", scheme.panel_dark),
                };
                let im_btn = egui::Button::new(
                    egui::RichText::new(im_label).strong().size(17.0),
                )
                .fill(im_fill)
                .min_size(egui::vec2(44.0, 30.0));
                if bar_ui
                    .add(im_btn)
                    .on_hover_text("日本語入力の切替 (Ctrl+Space / 半角・全角)")
                    .clicked()
                {
                    if self.im_state == 0 {
                        launch("fcitx5", &["-d"]);
                        self.set_status("日本語入力 (fcitx5) を起動しました".into());
                    } else {
                        launch("fcitx5-remote", &["-t"]);
                    }
                    self.last_poll = Instant::now() - Duration::from_secs(1);
                }
                painter.text(
                    egui::pos2(rect.right() - 18.0, rect.bottom() - 36.0),
                    egui::Align2::RIGHT_CENTER,
                    self.clock.clone(),
                    egui::FontId::proportional(20.0),
                    egui::Color32::WHITE,
                );
                if !self.status.is_empty() && self.status_at.elapsed() < Duration::from_secs(6) {
                    painter.text(
                        egui::pos2(rect.center().x, rect.bottom() - 36.0),
                        egui::Align2::CENTER_CENTER,
                        &self.status,
                        egui::FontId::proportional(15.0),
                        egui::Color32::WHITE,
                    );
                }

                // ---- Desks overview window
                if self.show_desks_overview {
                    let mut open = true;
                    egui::Window::new("Desks 一覧")
                        .open(&mut open)
                        .default_size([520.0, 360.0])
                        .show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                for d in 0..4 {
                                    if ui
                                        .selectable_label(self.desk == d, format!("Desk {}", d + 1))
                                        .clicked()
                                    {
                                        wm::set_desk_property(d);
                                        self.desk = d;
                                    }
                                }
                            });
                            ui.separator();
                            let wins = wm::list_windows();
                            if wins.is_empty() {
                                ui.label("開いているウィンドウはありません");
                            }
                            for (id, title) in wins {
                                if ui.button(format!("▣ {title}")).clicked() {
                                    wm::activate_window(id);
                                    self.show_desks_overview = false;
                                }
                            }
                        });
                    self.show_desks_overview = open;
                }
            });
    }
}

fn run_shell() -> eframe::Result {
    eframe::run_native(
        "デスクトップ",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("デスクトップ")
                .with_app_id("creative-shell")
                .with_fullscreen(true)
                .with_decorations(false),
            ..Default::default()
        },
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx, &current_scheme());
            Ok(Box::new(Shell {
                menu: None,
                show_desks_overview: false,
                status: String::new(),
                status_at: Instant::now(),
                desk: 0,
                im_state: 0,
                clock: now_local_string(),
                wallpaper: wallpaper_style(),
                last_poll: Instant::now() - Duration::from_secs(1),
            }))
        }),
    )
}

// ---------------------------------------------------------------- session
/// Session launcher: WM -> login -> shell -> (logout loops to login).
/// Runs as the desktop user under Xorg started by the system service.
fn run_session() {
    let exe = std::env::current_exe().expect("exe path");
    // Japanese input (fcitx5 + mozc) for every app in the session.
    for (k, v) in [
        ("GTK_IM_MODULE", "fcitx"),
        ("QT_IM_MODULE", "fcitx"),
        ("XMODIFIERS", "@im=fcitx"),
        ("SDL_IM_MODULE", "fcitx"),
    ] {
        std::env::set_var(k, v);
    }
    // IME + portal helpers (best effort; absence is logged, not fatal)
    for (cmd, args) in [
        ("fcitx5", vec!["-d"]),
        ("/usr/libexec/xdg-desktop-portal", vec![]),
    ] {
        let _ = std::process::Command::new(cmd).args(&args).spawn();
    }
    let mut wm_child = std::process::Command::new(&exe)
        .arg("wm")
        .spawn()
        .expect("start wm");
    loop {
        // Login must never go through the IME: with fcitx5/mozc active,
        // romaji password input is swallowed into preedit. Force the
        // login window to direct input; the desktop session keeps IME.
        let ok = std::process::Command::new(&exe)
            .arg("login")
            .env("XMODIFIERS", "@im=none")
            .env("GTK_IM_MODULE", "gtk-im-context-simple")
            .env("QT_IM_MODULE", "simple")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            // login closed without success: wait a moment and retry
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        let mut shell = std::process::Command::new(&exe)
            .arg("shell")
            .spawn()
            .expect("start shell");
        let _ = shell.wait();
        // Logout: close session apps so the login screen is not
        // hidden under (or typing into) the previous session.
        for pat in [
            "kirihari", "kasane", "firefox-esr", "alacritty",
        ] {
            let _ = std::process::Command::new("pkill")
                .args(["-x", pat])
                .status();
        }
        let _ = std::process::Command::new("pkill")
            .args(["-f", "creative-desktop (fm|editor|monitor|settings|installer|gpudemo)"])
            .status();
        // shell exited = logout; loop back to login unless WM died
        if let Ok(Some(_)) = wm_child.try_wait() {
            break;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("session");
    let arg2 = args.get(2).cloned();
    let result: Result<(), Box<dyn std::error::Error>> = match mode {
        "wm" => wm::run_wm(),
        "login" => {
            if login::run_login() {
                Ok(())
            } else {
                std::process::exit(1);
            }
        }
        "shell" => run_shell().map_err(|e| e.into()),
        "fm" => {
            let trash = arg2.as_deref() == Some("--trash");
            let start = if trash { None } else { arg2.clone() };
            apps::run_fm(start, trash).map_err(|e| e.into())
        }
        "editor" => apps::run_editor(arg2).map_err(|e| e.into()),
        "monitor" => apps::run_monitor().map_err(|e| e.into()),
        "settings" => apps::run_settings().map_err(|e| e.into()),
        "installer" => apps::run_installer().map_err(|e| e.into()),
        "gpudemo" => gpudemo::run_gpudemo().map_err(|e| e.into()),
        "screenshot" => match wm::screenshot() {
            Ok(p) => {
                println!("{p}");
                Ok(())
            }
            Err(e) => Err(e.into()),
        },
        "desk" => {
            let d: usize = arg2.and_then(|s| s.parse().ok()).unwrap_or(0);
            wm::set_desk_property(d);
            Ok(())
        }
        "session" => {
            run_session();
            Ok(())
        }
        "--version" | "version" => {
            println!("{OS_NAME} ({OS_NAME_EN}) desktop {VERSION}");
            Ok(())
        }
        other => {
            eprintln!("unknown mode: {other}");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("aios-desktop {mode}: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_time() {
        // 2026-12-29 21:00 JST = 2026-12-29 12:00 UTC
        let (y, mo, d, h, mi, s) = crate::common::civil_from_unix(1798545600 + 9 * 3600);
        assert_eq!((y, mo, d), (2026, 12, 29));
        assert_eq!((h, mi, s), (21, 0, 0));
    }

    #[test]
    fn settings_parse_corrupt() {
        let text = "wallpaper=2\nbroken line\n=orphan\nkb_layout = jp \nwallpaper=1\n";
        assert_eq!(crate::common::parse_setting(text, "wallpaper").as_deref(), Some("2"));
        assert_eq!(crate::common::parse_setting(text, "kb_layout").as_deref(), Some("jp"));
        assert_eq!(crate::common::parse_setting(text, "missing"), None);
        assert_eq!(crate::common::parse_setting("", "wallpaper"), None);
        assert_eq!(crate::common::parse_setting("\u{0} garbage", "x"), None);
    }
}
