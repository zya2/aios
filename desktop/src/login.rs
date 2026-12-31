//! AiOS （藍OS) login screen, clogin-inspired but original art/layout.
//! Demo auth: password hash in ~/.config/creative/passwd.sha256;
//! default password "creative" (documented in README, changeable in
//! Settings). This is a desktop gate, not PAM — stated in the README.
use crate::common::*;

pub const DEMO_USER: &str = "creator";
pub const DEFAULT_PASSWORD: &str = "creative";

fn hash_file() -> std::path::PathBuf {
    config_dir().join("passwd.sha256")
}

pub fn check_password(input: &str) -> bool {
    let expected = std::fs::read_to_string(hash_file())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| sha256_hex(DEFAULT_PASSWORD.as_bytes()));
    sha256_hex(input.as_bytes()) == expected
}

pub fn set_password(new: &str) -> String {
    let dir = config_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return format!("失敗: {e}");
    }
    let hash = sha256_hex(new.as_bytes());
    let tmp = dir.join("passwd.sha256.tmp");
    if let Err(e) = std::fs::write(&tmp, &hash)
        .and_then(|_| std::fs::rename(&tmp, hash_file()))
    {
        let _ = std::fs::remove_file(&tmp);
        return format!("失敗: {e}");
    }
    // Only claim success when the stored hash verifies.
    if check_password(new) {
        "パスワードを変更しました".into()
    } else {
        "失敗: 保存したパスワードを確認できません".into()
    }
}

struct Login {
    user: String,
    password: String,
    error: String,
    done: bool,
    focused_once: bool,
}

const INK_TEXT: egui::Color32 = egui::Color32::from_rgb(0xf2, 0xf5, 0xfa);
const DIM_TEXT: egui::Color32 = egui::Color32::from_rgb(0xb9, 0xc6, 0xdd);

impl eframe::App for Login {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        // Boot watchdog marker (v0.3.6): written on the first
        // painted frame so creative-xsession knows the login
        // screen actually reached the display before it starts
        // the compositor. Without this, picom (glx+vsync) was
        // started before login painted and a compositor hang on
        // the NVIDIA driver left a permanent black screen.
        if !self.focused_once {
            let _ = std::fs::write("/tmp/aios-login-ready", "1");
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        let scheme = current_scheme();
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                paint_backdrop(&painter, rect);
                let scale = (rect.height() / 900.0).clamp(0.65, 1.6);

                // ---- top bar: small logo only at left (no 藍OS lettering,
                // user feedback 2026-12-30: 「これの藍OSという文字を消した感じで」),
                // hostname + clock at right, divider line under.
                let bar_y = rect.top() + 30.0 * scale;
                draw_logo(
                    &painter,
                    egui::pos2(rect.left() + 36.0 * scale, bar_y),
                    17.0 * scale,
                );
                let hostname = std::fs::read_to_string("/etc/hostname")
                    .map(|s| s.trim().to_string())
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "aios".to_string());
                painter.text(
                    egui::pos2(rect.right() - 28.0 * scale, bar_y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{hostname}   {}", now_jst_string()),
                    egui::FontId::proportional(16.0 * scale),
                    DIM_TEXT,
                );
                painter.line_segment(
                    [
                        egui::pos2(rect.left() + 20.0 * scale, rect.top() + 56.0 * scale),
                        egui::pos2(rect.right() - 20.0 * scale, rect.top() + 56.0 * scale),
                    ],
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x5a, 0x72, 0x96)),
                );

                // ---- centre composition: large logo + small subtitle,
                // no large 「藍OS」 wordmark.
                let cx = rect.center().x;
                let logo_cy = rect.top() + rect.height() * 0.25;
                draw_logo(&painter, egui::pos2(cx, logo_cy), 92.0 * scale);
                painter.text(
                    egui::pos2(cx, logo_cy + 122.0 * scale),
                    egui::Align2::CENTER_CENTER,
                    format!("AiOS {VERSION} — クリエイティブ・ワークステーション"),
                    egui::FontId::proportional(16.0 * scale),
                    DIM_TEXT,
                );

                // ---- login panel (dark indigo, bevelled, workstation-dense)
                let panel = egui::Rect::from_center_size(
                    egui::pos2(cx, rect.top() + rect.height() * 0.68),
                    egui::vec2(540.0 * scale, 300.0 * scale),
                );
                painter.rect_filled(
                    panel.translate(egui::vec2(0.0, 6.0)),
                    2.0,
                    egui::Color32::from_rgba_unmultiplied(4, 8, 20, 130),
                );
                bevel(
                    &painter,
                    panel,
                    egui::Color32::from_rgb(0x1c, 0x2a, 0x4a),
                    &scheme,
                );
                let inner = panel.shrink2(egui::vec2(30.0 * scale, 20.0 * scale));
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                child.spacing_mut().item_spacing = egui::vec2(8.0, 10.0 * scale);

                // user tile row (creator; click selects + focuses password)
                let (tile, resp) =
                    child.allocate_exact_size(egui::vec2(150.0 * scale, 92.0 * scale), egui::Sense::click());
                let tile_fill = if resp.hovered() {
                    egui::Color32::from_rgb(0x2a, 0x3d, 0x66)
                } else {
                    egui::Color32::from_rgb(0x23, 0x33, 0x57)
                };
                bevel(child.painter(), tile, tile_fill, &scheme);
                child.painter().rect_stroke(
                    tile,
                    0.0,
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(0x8a, 0x6d, 0xc9)),
                );
                // avatar: head + shoulders, drawn (no emoji)
                let ac = egui::pos2(tile.center().x, tile.top() + 30.0 * scale);
                child.painter().circle_filled(
                    ac,
                    13.0 * scale,
                    egui::Color32::from_rgb(0xd9, 0xe2, 0xea),
                );
                child.painter().add(egui::Shape::convex_polygon(
                    vec![
                        egui::pos2(ac.x - 22.0 * scale, tile.top() + 62.0 * scale),
                        egui::pos2(ac.x - 12.0 * scale, tile.top() + 46.0 * scale),
                        egui::pos2(ac.x + 12.0 * scale, tile.top() + 46.0 * scale),
                        egui::pos2(ac.x + 22.0 * scale, tile.top() + 62.0 * scale),
                    ],
                    egui::Color32::from_rgb(0x7a, 0x5c, 0xb8),
                    egui::Stroke::NONE,
                ));
                child.painter().text(
                    egui::pos2(tile.center().x, tile.bottom() - 15.0 * scale),
                    egui::Align2::CENTER_CENTER,
                    DEMO_USER,
                    egui::FontId::proportional(16.0 * scale),
                    INK_TEXT,
                );
                if resp.clicked() {
                    self.user = DEMO_USER.to_string();
                    self.focused_once = false;
                }

                // fields
                let field = |child: &mut egui::Ui, label: &str| {
                    child.label(
                        egui::RichText::new(label)
                            .size(14.0 * scale)
                            .color(DIM_TEXT),
                    );
                };
                child.horizontal(|ui| {
                    field(ui, "ユーザー");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.user)
                            .desired_width(300.0 * scale)
                            .font(egui::FontId::proportional(17.0 * scale)),
                    );
                });
                let pw_id = egui::Id::new("aios-login-password");
                child.horizontal(|ui| {
                    field(ui, "パスワード");
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.password)
                            .id(pw_id)
                            .password(true)
                            .desired_width(300.0 * scale)
                            .font(egui::FontId::proportional(17.0 * scale)),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.try_login();
                    }
                });
                if !self.focused_once {
                    ctx.memory_mut(|m| m.request_focus(pw_id));
                    self.focused_once = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Enter))
                    && !self.password.is_empty()
                {
                    self.try_login();
                }

                let login_btn = egui::Button::new(
                    egui::RichText::new("ログイン")
                        .size(18.0 * scale)
                        .color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(0x5d, 0x4a, 0x8a))
                .min_size(egui::vec2(340.0 * scale, 42.0 * scale));
                if child.add(login_btn).clicked() {
                    self.try_login();
                }
                if !self.error.is_empty() {
                    child.colored_label(
                        egui::Color32::from_rgb(0xff, 0xa8, 0xa8),
                        &self.error,
                    );
                }

                // ---- bottom row: power actions (sudoers allows these)
                let mut bottom = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            egui::pos2(rect.left() + 28.0 * scale, rect.bottom() - 58.0 * scale),
                            egui::vec2(360.0 * scale, 40.0 * scale),
                        ))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                if bottom.button("再起動").clicked() {
                    if let Err(e) = launch_result("sudo", &["systemctl", "reboot"]) {
                        self.error = format!("再起動できません: {e}");
                    }
                }
                if bottom.button("電源を切る").clicked() {
                    if let Err(e) = launch_result("sudo", &["systemctl", "poweroff"]) {
                        self.error = format!("電源を切れません: {e}");
                    }
                }

                // ---- bottom-right hint
                painter.text(
                    egui::pos2(rect.right() - 28.0 * scale, rect.bottom() - 38.0 * scale),
                    egui::Align2::RIGHT_CENTER,
                    "日本語入力: ログイン後に Ctrl+Space",
                    egui::FontId::proportional(14.0 * scale),
                    DIM_TEXT,
                );
            });
        if self.done {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl Login {
    fn try_login(&mut self) {
        if self.user.trim() == DEMO_USER && check_password(&self.password) {
            // marker for the session launcher; if it cannot be
            // written the session would loop back here with no
            // explanation, so report it instead of pretending.
            match std::fs::write("/tmp/creative-login-ok", "1") {
                Ok(_) => self.done = true,
                Err(e) => {
                    self.error = format!("ログイン記録を書けません: {e}");
                }
            }
        } else {
            self.error = "ユーザー名かパスワードが違います".into();
            self.password.clear();
            self.focused_once = false;
        }
    }
}

/// Returns true when login succeeded.
pub fn run_login() -> bool {
    let _ = std::fs::remove_file("/tmp/creative-login-ok");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("藍OS ログイン")
            .with_app_id("creative-login")
            .with_fullscreen(true)
            .with_decorations(false),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "藍OS ログイン",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx, &current_scheme());
            Ok(Box::new(Login {
                user: DEMO_USER.to_string(),
                password: String::new(),
                error: String::new(),
                done: false,
                focused_once: false,
            }))
        }),
    ) {
        eprintln!("aios login: {e}");
    }
    std::path::Path::new("/tmp/creative-login-ok").exists()
}

// ------------------------------------------------------------ SHA-256 (own impl)
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bitlen = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha256_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
