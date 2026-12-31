//! 4Dwm-spirit reparenting window manager, written from scratch on x11rb.
//! Features: bevelled frames with title + minimise/maximise/close buttons,
//! drag move, edge/corner resize, focus raising, Alt-Tab, Alt-F4,
//! 4 virtual desks switched via the _CREATIVE_DESK root property,
//! fullscreen windows (browser video), basic EWMH close/state messages.
use std::collections::HashMap;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::COPY_DEPTH_FROM_PARENT;

use crate::common::{current_scheme, Scheme};

const BORDER: i32 = 6;
const TITLE: i32 = 28;
const BTN: i32 = 22;

/// Work area reserved for the shell (v0.3.5): maximised windows
/// must not cover the Toolchest (top-left, 14px margin + 196px
/// wide) or the Desks bar (bottom-left, 44px tall at 14px from
/// the bottom). The shell is one fullscreen window, so raising
/// it above a maximised app would hide the app behind the
/// painted desktop; reserving the strips is the honest fix and
/// keeps the Indigo layout. Fullscreen (video) still uses the
/// whole screen. On small screens the reservation shrinks so
/// the window stays usable.
pub const WORK_LEFT: i32 = 224;
pub const WORK_BOTTOM: i32 = 72;

/// Client geometry (x, y, w, h) for a maximised window.
pub fn maximised_geom(screen_w: i32, screen_h: i32) -> (i32, i32, i32, i32) {
    let left = if screen_w >= 900 { WORK_LEFT } else { 0 };
    let bottom = if screen_h >= 600 { WORK_BOTTOM } else { 0 };
    (
        left + BORDER,
        TITLE + BORDER,
        (screen_w - left - BORDER * 2).max(200),
        (screen_h - bottom - TITLE - BORDER * 2).max(150),
    )
}

/// _NET_WORKAREA value: x, y, width, height.
pub fn workarea(screen_w: i32, screen_h: i32) -> [u32; 4] {
    let left = if screen_w >= 900 { WORK_LEFT } else { 0 };
    let bottom = if screen_h >= 600 { WORK_BOTTOM } else { 0 };
    [
        left as u32,
        0,
        (screen_w - left).max(0) as u32,
        (screen_h - bottom).max(0) as u32,
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    Move,
    Resize(u8), // bitmask: 1 left 2 right 4 top 8 bottom
}

struct Client {
    frame: Window,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    desk: usize,
    minimised: bool,
    maximised: bool,
    fullscreen: bool,
    saved: (i32, i32, i32, i32),
    title: String,
}

struct Wm {
    conn: RustConnection,
    root: Window,
    screen_w: i32,
    screen_h: i32,
    clients: HashMap<Window, Client>,
    frame_to_client: HashMap<Window, Window>,
    focused: Option<Window>,
    desk: usize,
    scheme: Scheme,
    font: Option<ab_glyph::FontVec>,
    atoms: HashMap<&'static str, Atom>,
    drag: Option<(Window, DragKind, i32, i32, i32, i32, i32, i32)>, // win,kind,startx,starty,orig x,y,w,h
    cascade: i32,
    /// Most-recently-used window order for Alt-Tab.
    mru: Vec<Window>,
    last_title_click: Option<(Window, std::time::Instant)>,
}

fn rgb(c: egui::Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32
}

impl Wm {
    fn atom(&mut self, name: &'static str) -> Atom {
        if let Some(a) = self.atoms.get(name) {
            return *a;
        }
        let a = self
            .conn
            .intern_atom(false, name.as_bytes())
            .map(|c| c.reply().map(|r| r.atom).unwrap_or(0))
            .unwrap_or(0);
        self.atoms.insert(name, a);
        a
    }

    fn get_title(&self, win: Window) -> String {
        for name in ["_NET_WM_NAME", "WM_NAME"] {
            let atom = self
                .conn
                .intern_atom(false, name.as_bytes())
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.atom)
                .unwrap_or(0);
            if atom == 0 {
                continue;
            }
            if let Ok(cookie) = self.conn.get_property(false, win, atom, AtomEnum::ANY, 0, 256) {
                if let Ok(reply) = cookie.reply() {
                    if !reply.value.is_empty() {
                        return String::from_utf8_lossy(&reply.value).to_string();
                    }
                }
            }
        }
        "ウィンドウ".to_string()
    }

    fn wm_class(&self, win: Window) -> String {
        if let Ok(cookie) =
            self.conn
                .get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 256)
        {
            if let Ok(reply) = cookie.reply() {
                return String::from_utf8_lossy(&reply.value).replace('\0', " ");
            }
        }
        String::new()
    }

    fn is_special(&self, win: Window) -> bool {
        let class = self.wm_class(win);
        let title = self.get_title(win);
        class.contains("creative-shell")
            || class.contains("creative-login")
            || title == "ログイン"
            || title == "デスクトップ"
    }

    fn frame_geom(c: &Client) -> (i32, i32, i32, i32) {
        if c.fullscreen {
            (c.x, c.y, c.w, c.h)
        } else {
            (
                c.x - BORDER,
                c.y - TITLE - BORDER,
                c.w + BORDER * 2,
                c.h + TITLE + BORDER * 2,
            )
        }
    }

    fn apply_geom(&self, win: Window) {
        if let Some(c) = self.clients.get(&win) {
            let (fx, fy, fw, fh) = Self::frame_geom(c);
            let _ = self.conn.configure_window(
                c.frame,
                &ConfigureWindowAux::new()
                    .x(fx)
                    .y(fy)
                    .width(fw.max(40) as u32)
                    .height(fh.max(40) as u32),
            );
            if c.fullscreen {
                let _ = self.conn.configure_window(
                    win,
                    &ConfigureWindowAux::new()
                        .x(0)
                        .y(0)
                        .width(c.w as u32)
                        .height(c.h as u32),
                );
            } else {
                let _ = self.conn.configure_window(
                    win,
                    &ConfigureWindowAux::new()
                        .x(BORDER)
                        .y(TITLE + BORDER)
                        .width(c.w.max(20) as u32)
                        .height(c.h.max(20) as u32),
                );
            }
            self.send_configure(win);
        }
    }

    fn send_configure(&self, win: Window) {
        if let Some(c) = self.clients.get(&win) {
            let ev = ConfigureNotifyEvent {
                response_type: CONFIGURE_NOTIFY_EVENT,
                sequence: 0,
                event: win,
                window: win,
                above_sibling: 0,
                x: c.x as i16,
                y: c.y as i16,
                width: c.w as u16,
                height: c.h as u16,
                border_width: 0,
                override_redirect: false,
            };
            let _ = self
                .conn
                .send_event(false, win, EventMask::STRUCTURE_NOTIFY, ev);
        }
    }

    fn draw_frame(&self, win: Window) {
        let Some(c) = self.clients.get(&win) else {
            return;
        };
        if c.fullscreen {
            return;
        }
        let (_, _, fw, fh) = Self::frame_geom(c);
        let active = self.focused == Some(win);
        let title_bg = if active {
            self.scheme.title_active
        } else {
            self.scheme.title_inactive
        };
        // Render frame into an RGB buffer, then put_image.
        let (w, h) = (fw.max(1) as usize, fh.max(1) as usize);
        let mut buf = vec![0u8; w * h * 4];
        let mut px = |x: i32, y: i32, col: egui::Color32| {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                let i = (y as usize * w + x as usize) * 4;
                buf[i] = col.b();
                buf[i + 1] = col.g();
                buf[i + 2] = col.r();
                buf[i + 3] = 0xff;
            }
        };
        let panel = self.scheme.panel;
        let light = self.scheme.bevel_light;
        let dark = self.scheme.bevel_dark;
        // Only the chrome is visible: title bar + borders. The
        // interior is covered by the client window.
        for y in 0..fh {
            let chrome_row = y < BORDER + TITLE || y >= fh - BORDER;
            for x in 0..fw {
                if !chrome_row && x >= BORDER && x < fw - BORDER {
                    continue;
                }
                let in_title = y >= BORDER && y < BORDER + TITLE && x >= BORDER && x < fw - BORDER;
                let col = if in_title { title_bg } else { panel };
                px(x, y, col);
            }
        }
        // bevels: outer + title inset
        for x in 0..fw {
            px(x, 0, light);
            px(x, 1, light);
            px(x, fh - 1, dark);
            px(x, fh - 2, dark);
        }
        for y in 0..fh {
            px(0, y, light);
            px(1, y, light);
            px(fw - 1, y, dark);
            px(fw - 2, y, dark);
        }
        // buttons: minimise, maximise, close at title right
        let by = BORDER + 3;
        let buttons = self.button_rects(c);
        for (i, (bx, bw)) in buttons.iter().enumerate() {
            for y in by..by + BTN {
                for x in *bx..*bx + *bw {
                    px(x, y, panel);
                }
            }
            for x in *bx..*bx + *bw {
                px(x, by, light);
                px(x, by + BTN - 1, dark);
            }
            for y in by..by + BTN {
                px(*bx, y, light);
                px(*bx + *bw - 1, y, dark);
            }
            let ink = self.scheme.text;
            match i {
                0 => {
                    // minimise: bar
                    for x in bx + 5..bx + bw - 5 {
                        px(x, by + BTN - 7, ink);
                        px(x, by + BTN - 6, ink);
                    }
                }
                1 => {
                    // maximise: square
                    for x in bx + 5..bx + bw - 5 {
                        px(x, by + 5, ink);
                        px(x, by + 6, ink);
                        px(x, by + BTN - 6, ink);
                    }
                    for y in by + 5..by + BTN - 5 {
                        px(bx + 5, y, ink);
                        px(bx + bw - 6, y, ink);
                    }
                }
                _ => {
                    // close: X
                    for t in 0..12 {
                        px(bx + 5 + t, by + 5 + t, ink);
                        px(bx + 6 + t, by + 5 + t, ink);
                        px(bx + 5 + t, by + BTN - 6 - t, ink);
                        px(bx + 6 + t, by + BTN - 6 - t, ink);
                    }
                }
            }
        }
        // title text
        if let Some(font) = &self.font {
            use ab_glyph::{Font, ScaleFont};
            let scale = ab_glyph::PxScale::from(16.0);
            let scaled = font.as_scaled(scale);
            let mut cx = (BORDER + 8) as f32;
            let baseline = (BORDER + TITLE - 8) as f32;
            let max_x = buttons.first().map(|b| b.0 - 6).unwrap_or(fw - BORDER);
            for ch in c.title.chars() {
                let glyph = scaled.scaled_glyph(ch);
                let adv = scaled.h_advance(glyph.id);
                if cx + adv > max_x as f32 {
                    break;
                }
                if let Some(outlined) = scaled.outline_glyph(glyph) {
                    let bounds = outlined.px_bounds();
                    outlined.draw(|gx, gy, cov| {
                        if cov > 0.35 {
                            px(
                                cx as i32 + bounds.min.x as i32 + gx as i32,
                                baseline as i32 + bounds.min.y as i32 + gy as i32,
                                egui::Color32::WHITE,
                            );
                        }
                    });
                }
                cx += adv;
            }
        }
        let gc = self.conn.generate_id().unwrap_or(0);
        if gc != 0 {
            let _ = self.conn.create_gc(gc, c.frame, &CreateGCAux::new());
            // Upload only the chrome strips: title bar, bottom
            // border, and the two side borders. Uploading the
            // full frame on every drag motion event made window
            // dragging crawl on CPU-rendered displays.
            let top_rows = ((BORDER + TITLE) as usize).min(h);
            let _ = self.conn.put_image(
                ImageFormat::Z_PIXMAP, c.frame, gc,
                w as u16, top_rows as u16, 0, 0, 0, 24,
                &buf[..top_rows * w * 4],
            );
            if h > top_rows {
                let bot = (BORDER as usize).min(h - top_rows);
                let y0 = h - bot;
                let _ = self.conn.put_image(
                    ImageFormat::Z_PIXMAP, c.frame, gc,
                    w as u16, bot as u16, 0, y0 as i16, 0, 24,
                    &buf[y0 * w * 4..],
                );
                // side borders between title and bottom
                let mid_y = top_rows;
                let mid_h = y0.saturating_sub(mid_y);
                if mid_h > 0 {
                    let bw = (BORDER as usize).min(w);
                    let mut left = Vec::with_capacity(bw * mid_h * 4);
                    let mut right = Vec::with_capacity(bw * mid_h * 4);
                    for row in mid_y..mid_y + mid_h {
                        left.extend_from_slice(&buf[(row * w) * 4..(row * w + bw) * 4]);
                        right.extend_from_slice(
                            &buf[(row * w + w - bw) * 4..(row * w + w) * 4],
                        );
                    }
                    let _ = self.conn.put_image(
                        ImageFormat::Z_PIXMAP, c.frame, gc,
                        bw as u16, mid_h as u16, 0, mid_y as i16, 0, 24,
                        &left,
                    );
                    let _ = self.conn.put_image(
                        ImageFormat::Z_PIXMAP, c.frame, gc,
                        bw as u16, mid_h as u16,
                        (w - bw) as i16, mid_y as i16, 0, 24,
                        &right,
                    );
                }
            }
            let _ = self.conn.free_gc(gc);
        }
        let _ = rgb(panel);
    }

    fn button_rects(&self, c: &Client) -> Vec<(i32, i32)> {
        let (_, _, fw, _) = Self::frame_geom(c);
        let bw = BTN + 4;
        let mut v = Vec::new();
        for i in 0..3 {
            let bx = fw - BORDER - (3 - i) * (bw + 3) + 3;
            v.push((bx, bw));
        }
        v
    }

    fn focus(&mut self, win: Option<Window>) {
        let old = self.focused;
        self.focused = win;
        if let Some(w) = win {
            self.mru.retain(|x| *x != w);
            self.mru.insert(0, w);
        }
        if let Some(w) = win {
            let _ = self
                .conn
                .set_input_focus(InputFocus::PARENT, w, x11rb::CURRENT_TIME);
            if let Some(c) = self.clients.get(&w) {
                let frame = c.frame;
                let _ = self.conn.configure_window(
                    frame,
                    &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
                );
            }
        }
        if let Some(o) = old {
            if Some(o) != win {
                self.draw_frame(o);
            }
        }
        if let Some(w) = win {
            self.draw_frame(w);
        }
        let _ = self.conn.flush();
    }

    fn manage(&mut self, win: Window) {
        if self.is_special(win) {
            // login / shell: fullscreen, no frame
            let _ = self.conn.configure_window(
                win,
                &ConfigureWindowAux::new()
                    .x(0)
                    .y(0)
                    .width(self.screen_w as u32)
                    .height(self.screen_h as u32),
            );
            let _ = self.conn.map_window(win);
            let _ = self.conn.configure_window(
                win,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
            // No explicit set_input_focus here: forcing focus
            // before the window is viewable left keyboard focus
            // nowhere and the login password field received no
            // keys in QEMU verification (v0.3.4). PointerRoot
            // default focus worked before; keep it.
            let _ = self.conn.flush();
            return;
        }
        if self.clients.contains_key(&win) {
            let _ = self.conn.map_window(win);
            return;
        }
        let geom = self
            .conn
            .get_geometry(win)
            .ok()
            .and_then(|c| c.reply().ok());
        let (mut w, mut h) = geom
            .map(|g| (g.width as i32, g.height as i32))
            .unwrap_or((900, 600));
        if w < 200 {
            w = 900;
        }
        if h < 150 {
            h = 600;
        }
        let (wx, _wy, ww, wh) = maximised_geom(self.screen_w, self.screen_h);
        w = w.min(ww).max(200);
        h = h.min(wh).max(150);
        self.cascade = (self.cascade + 36) % 240;
        let x = ((self.screen_w - w) / 2 + self.cascade - 120).max(wx + 4);
        let y = ((self.screen_h - h) / 2 + self.cascade - 80).max(TITLE + BORDER + 30);
        let frame = self.conn.generate_id().unwrap_or(0);
        if frame == 0 {
            return;
        }
        let title = self.get_title(win);
        let client = Client {
            frame,
            x,
            y,
            w,
            h,
            desk: self.desk,
            minimised: false,
            maximised: false,
            fullscreen: false,
            saved: (x, y, w, h),
            title,
        };
        let (fx, fy, fw, fh) = Self::frame_geom(&client);
        let _ = self.conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            frame,
            self.root,
            fx as i16,
            fy as i16,
            fw as u16,
            fh as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .background_pixel(rgb(self.scheme.panel))
                .event_mask(
                    EventMask::EXPOSURE
                        | EventMask::BUTTON_PRESS
                        | EventMask::BUTTON_RELEASE
                        | EventMask::POINTER_MOTION
                        | EventMask::SUBSTRUCTURE_NOTIFY,
                ),
        );
        // Click-to-focus: synchronous passive grab on the client
        // so a click anywhere in the window raises/focuses it,
        // then replay the click to the app.
        let _ = self.conn.grab_button(
            false,
            win,
            EventMask::BUTTON_PRESS,
            GrabMode::SYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            ButtonIndex::ANY,
            ModMask::ANY,
        );
        let _ = self.conn.change_save_set(SetMode::INSERT, win);
        let _ = self.conn.reparent_window(win, frame, BORDER as i16, (TITLE + BORDER) as i16);
        let _ = self.conn.map_window(win);
        let _ = self.conn.map_window(frame);
        self.frame_to_client.insert(frame, win);
        self.clients.insert(win, client);
        self.apply_geom(win);
        self.focus(Some(win));
        self.draw_frame(win);
        let _ = self.conn.flush();
    }

    fn unmanage(&mut self, win: Window) {
        self.mru.retain(|x| *x != win);
        if let Some(c) = self.clients.remove(&win) {
            self.frame_to_client.remove(&c.frame);
            let _ = self.conn.destroy_window(c.frame);
            if self.focused == Some(win) {
                self.focused = None;
                // focus topmost remaining on this desk
                let next = self
                    .clients
                    .iter()
                    .find(|(_, c)| c.desk == self.desk && !c.minimised)
                    .map(|(w, _)| *w);
                self.focus(next);
            }
        }
        let _ = self.conn.flush();
    }

    fn close_client(&mut self, win: Window) {
        // WM_DELETE_WINDOW if supported, else kill
        let protocols = self.atom("WM_PROTOCOLS");
        let delete = self.atom("WM_DELETE_WINDOW");
        let mut supported = false;
        if let Ok(cookie) =
            self.conn
                .get_property(false, win, protocols, AtomEnum::ANY, 0, 64)
        {
            if let Ok(reply) = cookie.reply() {
                for chunk in reply.value.chunks_exact(4) {
                    if u32::from_ne_bytes(chunk.try_into().unwrap()) == delete {
                        supported = true;
                    }
                }
            }
        }
        if supported {
            let ev = ClientMessageEvent {
                response_type: CLIENT_MESSAGE_EVENT,
                format: 32,
                sequence: 0,
                window: win,
                type_: protocols,
                data: [delete, x11rb::CURRENT_TIME, 0, 0, 0].into(),
            };
            let _ = self.conn.send_event(false, win, EventMask::NO_EVENT, ev);
        } else {
            let _ = self.conn.kill_client(win);
        }
        let _ = self.conn.flush();
    }

    fn set_desk(&mut self, desk: usize) {
        self.desk = desk.min(3);
        let wins: Vec<Window> = self.clients.keys().copied().collect();
        for win in wins {
            let (frame, show) = {
                let c = &self.clients[&win];
                (c.frame, c.desk == self.desk && !c.minimised)
            };
            if show {
                let _ = self.conn.map_window(frame);
                self.draw_frame(win);
            } else {
                let _ = self.conn.unmap_window(frame);
            }
        }
        let atom = self.atom("_CREATIVE_DESK_CURRENT");
        let _ = self.conn.change_property32(
            PropMode::REPLACE,
            self.root,
            atom,
            AtomEnum::CARDINAL,
            &[self.desk as u32],
        );
        let next = self
            .clients
            .iter()
            .find(|(_, c)| c.desk == self.desk && !c.minimised)
            .map(|(w, _)| *w);
        self.focus(next);
        let _ = self.conn.flush();
    }

    fn set_maximised(&mut self, win: Window, want: bool) {
        let (sw, sh) = (self.screen_w, self.screen_h);
        if let Some(c) = self.clients.get_mut(&win) {
            if want && !c.maximised && !c.fullscreen {
                c.saved = (c.x, c.y, c.w, c.h);
                let (x, y, w, h) = maximised_geom(sw, sh);
                c.x = x;
                c.y = y;
                c.w = w;
                c.h = h;
                c.maximised = true;
            } else if !want && c.maximised {
                let (x, y, w, h) = c.saved;
                c.x = x;
                c.y = y;
                c.w = w;
                c.h = h;
                c.maximised = false;
            } else {
                return;
            }
        } else {
            return;
        }
        self.apply_geom(win);
        self.draw_frame(win);
        self.update_net_state(win);
        let _ = self.conn.flush();
    }

    fn toggle_maximise(&mut self, win: Window) {
        let want = self
            .clients
            .get(&win)
            .map(|c| !c.maximised)
            .unwrap_or(false);
        self.set_maximised(win, want);
    }

    /// Keep _NET_WM_STATE on the client truthful (maximised /
    /// fullscreen), so apps that read it back see reality.
    fn update_net_state(&mut self, win: Window) {
        let (maximised, fullscreen) = match self.clients.get(&win) {
            Some(c) => (c.maximised, c.fullscreen),
            None => return,
        };
        let state_atom = self.atom("_NET_WM_STATE");
        let mut atoms = Vec::new();
        if fullscreen {
            atoms.push(self.atom("_NET_WM_STATE_FULLSCREEN"));
        }
        if maximised {
            atoms.push(self.atom("_NET_WM_STATE_MAXIMIZED_HORZ"));
            atoms.push(self.atom("_NET_WM_STATE_MAXIMIZED_VERT"));
        }
        let _ = self.conn.change_property32(
            PropMode::REPLACE,
            win,
            state_atom,
            AtomEnum::ATOM,
            &atoms,
        );
    }

    fn minimise(&mut self, win: Window) {
        if let Some(c) = self.clients.get_mut(&win) {
            c.minimised = true;
            let frame = c.frame;
            let _ = self.conn.unmap_window(frame);
        }
        if self.focused == Some(win) {
            self.focused = None;
        }
        let _ = self.conn.flush();
    }

    fn run(&mut self) {
        // Adopt existing windows
        let existing: Vec<Window> = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.children)
            .unwrap_or_default();
        {
            {
                for win in existing {
                    let viewable = self
                        .conn
                        .get_window_attributes(win)
                        .ok()
                        .and_then(|c| c.reply().ok())
                        .map(|a| a.map_state == MapState::VIEWABLE && !a.override_redirect)
                        .unwrap_or(false);
                    if viewable {
                        self.manage(win);
                    }
                }
            }
        }
        let mut pending: std::collections::VecDeque<Event> =
            std::collections::VecDeque::new();
        loop {
            let mut event = match pending.pop_front() {
                Some(e) => e,
                None => match self.conn.wait_for_event() {
                    Ok(e) => e,
                    Err(_) => break,
                },
            };
            // Coalesce drag motion: while dragging, drain queued
            // MotionNotify events and keep only the newest
            // position. Processing every stale position made the
            // window lag behind the pointer, worst on CPU
            // rendering where each step also repaints the client.
            if self.drag.is_some() {
                if let Event::MotionNotify(_) = event {
                    loop {
                        match self.conn.poll_for_event() {
                            Ok(Some(Event::MotionNotify(e2))) => {
                                event = Event::MotionNotify(e2);
                            }
                            Ok(Some(other)) => {
                                pending.push_back(other);
                                break;
                            }
                            _ => break,
                        }
                    }
                }
            }
            match event {
                Event::MapRequest(e) => self.manage(e.window),
                Event::ConfigureRequest(e) => {
                    if let Some(c) = self.clients.get_mut(&e.window) {
                        if !c.maximised && !c.fullscreen {
                            if e.value_mask.contains(ConfigWindow::WIDTH) {
                                c.w = (e.width as i32).clamp(200, self.screen_w);
                            }
                            if e.value_mask.contains(ConfigWindow::HEIGHT) {
                                c.h = (e.height as i32).clamp(120, self.screen_h);
                            }
                        }
                        let win = e.window;
                        self.apply_geom(win);
                        self.draw_frame(win);
                    } else if self.is_special(e.window) {
                        // login/shell: always fullscreen, ignore
                        // the app's own 800x600 configure requests
                        let _ = self.conn.configure_window(
                            e.window,
                            &ConfigureWindowAux::new()
                                .x(0)
                                .y(0)
                                .width(self.screen_w as u32)
                                .height(self.screen_h as u32),
                        );
                    } else {
                        let aux = ConfigureWindowAux::from_configure_request(&e)
                            .sibling(None)
                            .stack_mode(None);
                        let _ = self.conn.configure_window(e.window, &aux);
                    }
                    let _ = self.conn.flush();
                }
                Event::UnmapNotify(e) => {
                    if self.clients.contains_key(&e.window) {
                        // client withdrew (or minimised by itself)
                        let minimised = self.clients[&e.window].minimised;
                        if !minimised && e.event == self.root {
                            self.unmanage(e.window);
                        }
                    }
                }
                Event::DestroyNotify(e) => {
                    if self.clients.contains_key(&e.window) {
                        self.unmanage(e.window);
                    }
                }
                Event::Expose(e) => {
                    if let Some(win) = self.frame_to_client.get(&e.window).copied() {
                        self.draw_frame(win);
                        let _ = self.conn.flush();
                    }
                }
                Event::PropertyNotify(e) => {
                    if e.window == self.root {
                        let desk_atom = self.atom("_CREATIVE_DESK");
                        if e.atom == desk_atom {
                            let desk_val = self
                                .conn
                                .get_property(false, self.root, desk_atom, AtomEnum::ANY, 0, 1)
                                .ok()
                                .and_then(|c| c.reply().ok())
                                .and_then(|r| {
                                    (r.value.len() >= 4).then(|| {
                                        u32::from_ne_bytes(r.value[..4].try_into().unwrap())
                                            as usize
                                    })
                                });
                            if let Some(d) = desk_val {
                                self.set_desk(d);
                            }
                        }
                    } else if self.clients.contains_key(&e.window) {
                        let title = self.get_title(e.window);
                        if let Some(c) = self.clients.get_mut(&e.window) {
                            c.title = title;
                        }
                        self.draw_frame(e.window);
                        let _ = self.conn.flush();
                    }
                }
                Event::ClientMessage(e) => {
                    let net_state = self.atom("_NET_WM_STATE");
                    let net_close = self.atom("_NET_CLOSE_WINDOW");
                    let net_active = self.atom("_NET_ACTIVE_WINDOW");
                    if e.type_ == net_close {
                        self.close_client(e.window);
                    } else if e.type_ == net_active {
                        if self.clients.contains_key(&e.window) {
                            let d = self.clients[&e.window].desk;
                            if d != self.desk {
                                self.set_desk(d);
                            }
                            if let Some(c) = self.clients.get_mut(&e.window) {
                                c.minimised = false;
                                let frame = c.frame;
                                let _ = self.conn.map_window(frame);
                            }
                            self.focus(Some(e.window));
                        }
                    } else if e.type_ == net_state && self.clients.contains_key(&e.window) {
                        let fullscreen_atom = self.atom("_NET_WM_STATE_FULLSCREEN");
                        let max_h = self.atom("_NET_WM_STATE_MAXIMIZED_HORZ");
                        let max_v = self.atom("_NET_WM_STATE_MAXIMIZED_VERT");
                        let data = e.data.as_data32();
                        if data[1] == max_h || data[2] == max_h
                            || data[1] == max_v || data[2] == max_v
                        {
                            let cur = self.clients[&e.window].maximised;
                            let want = data[0] == 1 || (data[0] == 2 && !cur);
                            self.set_maximised(e.window, want);
                        }
                        if data[1] == fullscreen_atom || data[2] == fullscreen_atom {
                            let want = data[0] == 1 || (data[0] == 2 && !self.clients[&e.window].fullscreen);
                            let (sw, sh) = (self.screen_w, self.screen_h);
                            if let Some(c) = self.clients.get_mut(&e.window) {
                                if want && !c.fullscreen {
                                    c.saved = (c.x, c.y, c.w, c.h);
                                    c.fullscreen = true;
                                    c.x = 0;
                                    c.y = 0;
                                    c.w = sw;
                                    c.h = sh;
                                } else if !want && c.fullscreen {
                                    c.fullscreen = false;
                                    let (x, y, w, h) = c.saved;
                                    c.x = x;
                                    c.y = y;
                                    c.w = w;
                                    c.h = h;
                                }
                            }
                            self.apply_geom(e.window);
                            self.draw_frame(e.window);
                            self.update_net_state(e.window);
                            let _ = self.conn.flush();
                        }
                    }
                }
                Event::ButtonPress(e) => {
                    if let Some(win) = self.frame_to_client.get(&e.event).copied() {
                        self.focus(Some(win));
                        let (fx, fy) = {
                            let c = &self.clients[&win];
                            let g = Self::frame_geom(c);
                            (g.0, g.1)
                        };
                        let lx = e.root_x as i32 - fx;
                        let ly = e.root_y as i32 - fy;
                        let buttons = self.button_rects(&self.clients[&win]);
                        let by = BORDER + 3;
                        let mut handled = false;
                        if ly >= by && ly < by + BTN {
                            for (i, (bx, bw)) in buttons.iter().enumerate() {
                                if lx >= *bx && lx < *bx + *bw {
                                    handled = true;
                                    match i {
                                        0 => self.minimise(win),
                                        1 => self.toggle_maximise(win),
                                        _ => self.close_client(win),
                                    }
                                }
                            }
                        }
                        if !handled && e.detail == 1 && ly < TITLE + BORDER {
                            // Double-click on the title bar toggles
                            // maximise (work-area sized).
                            let now = std::time::Instant::now();
                            let double = self
                                .last_title_click
                                .map(|(w, t)| {
                                    w == win
                                        && now.duration_since(t)
                                            < std::time::Duration::from_millis(400)
                                })
                                .unwrap_or(false);
                            self.last_title_click = Some((win, now));
                            if double {
                                self.last_title_click = None;
                                self.toggle_maximise(win);
                                handled = true;
                            }
                        }
                        if !handled && e.detail == 1 {
                            let (_, _, fw, fh) = Self::frame_geom(&self.clients[&win]);
                            let mut mask = 0u8;
                            if lx < BORDER + 4 {
                                mask |= 1;
                            }
                            if lx > fw - BORDER - 4 {
                                mask |= 2;
                            }
                            if ly < BORDER + 4 {
                                mask |= 4;
                            }
                            if ly > fh - BORDER - 4 {
                                mask |= 8;
                            }
                            let c = &self.clients[&win];
                            let kind = if mask != 0 && !c.maximised {
                                DragKind::Resize(mask)
                            } else if ly < TITLE + BORDER && !c.maximised {
                                DragKind::Move
                            } else {
                                DragKind::Move
                            };
                            if ly < TITLE + BORDER || mask != 0 {
                                self.drag = Some((
                                    win,
                                    kind,
                                    e.root_x as i32,
                                    e.root_y as i32,
                                    c.x,
                                    c.y,
                                    c.w,
                                    c.h,
                                ));
                                let _ = self.conn.grab_pointer(
                                    false,
                                    self.root,
                                    EventMask::POINTER_MOTION | EventMask::BUTTON_RELEASE,
                                    GrabMode::ASYNC,
                                    GrabMode::ASYNC,
                                    x11rb::NONE,
                                    x11rb::NONE,
                                    x11rb::CURRENT_TIME,
                                );
                            }
                        }
                        let _ = self.conn.flush();
                    } else if self.clients.contains_key(&e.event) {
                        self.focus(Some(e.event));
                        // replay the grabbed click into the app
                        let _ = self.conn.allow_events(
                            Allow::REPLAY_POINTER,
                            x11rb::CURRENT_TIME,
                        );
                        let _ = self.conn.flush();
                    }
                }
                Event::MotionNotify(e) => {
                    if let Some((win, kind, sx, sy, ox, oy, ow, oh)) = self.drag {
                        let dx = e.root_x as i32 - sx;
                        let dy = e.root_y as i32 - sy;
                        if let Some(c) = self.clients.get_mut(&win) {
                            match kind {
                                DragKind::Move => {
                                    // Keep at least part of the
                                    // title bar on screen so the
                                    // window can always be grabbed
                                    // back.
                                    c.x = (ox + dx).clamp(-(ow - 80), self.screen_w - 80);
                                    c.y = (oy + dy)
                                        .clamp(TITLE + BORDER, self.screen_h - 40);
                                }
                                DragKind::Resize(mask) => {
                                    if mask & 2 != 0 {
                                        c.w = (ow + dx).clamp(240, self.screen_w);
                                    }
                                    if mask & 8 != 0 {
                                        c.h = (oh + dy).clamp(160, self.screen_h);
                                    }
                                    if mask & 1 != 0 {
                                        let nw = (ow - dx).max(240);
                                        c.x = ox + (ow - nw);
                                        c.w = nw;
                                    }
                                    if mask & 4 != 0 {
                                        let nh = (oh - dy).max(160);
                                        c.y = (oy + (oh - nh)).max(TITLE + BORDER);
                                        c.h = nh;
                                    }
                                }
                            }
                        }
                        if kind == DragKind::Move {
                            if let Some(c) = self.clients.get(&win) {
                                let (fx, fy, _, _) = Self::frame_geom(c);
                                let _ = self.conn.configure_window(
                                    c.frame,
                                    &ConfigureWindowAux::new().x(fx).y(fy),
                                );
                            }
                        } else {
                            self.apply_geom(win);
                            self.draw_frame(win);
                        }
                        let _ = self.conn.flush();
                    }
                }
                Event::ButtonRelease(_) => {
                    if let Some((win, _, _, _, _, _, _, _)) = self.drag.take() {
                        // Final geometry notification for the
                        // client (skipped during move drags).
                        self.apply_geom(win);
                        let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
                        let _ = self.conn.flush();
                    }
                }
                Event::KeyPress(e) => {
                    // Alt-Tab (keycode 23 on evdev) / Alt-F4 (70)
                    let alt = e.state.contains(KeyButMask::MOD1);
                    if alt && e.detail == 23 {
                        // MRU order: first Alt-Tab goes to the
                        // previously used window.
                        let wins: Vec<Window> = self
                            .mru
                            .iter()
                            .copied()
                            .filter(|w| {
                                self.clients
                                    .get(w)
                                    .map(|c| c.desk == self.desk && !c.minimised)
                                    .unwrap_or(false)
                            })
                            .collect();
                        if wins.len() > 1 {
                            let idx = self
                                .focused
                                .and_then(|f| wins.iter().position(|w| *w == f))
                                .unwrap_or(0);
                            let next = wins[(idx + 1) % wins.len()];
                            self.focus(Some(next));
                        }
                    } else if alt && e.detail == 70 {
                        if let Some(w) = self.focused {
                            self.close_client(w);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

pub fn run_wm() -> Result<(), Box<dyn std::error::Error>> {
    let (conn, screen_num) = x11rb::connect(None)?;
    let setup = conn.setup();
    let screen = &setup.roots[screen_num];
    let root = screen.root;
    let (sw, sh) = (screen.width_in_pixels as i32, screen.height_in_pixels as i32);
    // Become the WM: SubstructureRedirect on root (fails if another WM runs)
    conn.change_window_attributes(
        root,
        &ChangeWindowAttributesAux::new().event_mask(
            EventMask::SUBSTRUCTURE_REDIRECT
                | EventMask::SUBSTRUCTURE_NOTIFY
                | EventMask::PROPERTY_CHANGE
                | EventMask::BUTTON_PRESS
                | EventMask::KEY_PRESS,
        ),
    )?
    .check()?;
    // Alt-Tab / Alt-F4 grabs
    for keycode in [23u8, 70] {
        let _ = conn.grab_key(
            true,
            root,
            ModMask::M1,
            keycode,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        );
    }
    let font = [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ]
    .iter()
    .find_map(|p| std::fs::read(p).ok())
    .and_then(|b| ab_glyph::FontVec::try_from_vec(b).ok());
    let mut wm = Wm {
        conn,
        root,
        screen_w: sw,
        screen_h: sh,
        clients: HashMap::new(),
        frame_to_client: HashMap::new(),
        focused: None,
        desk: 0,
        scheme: current_scheme(),
        font,
        atoms: HashMap::new(),
        drag: None,
        cascade: 0,
        mru: Vec::new(),
        last_title_click: None,
    };
    // EWMH supported list
    let supported = wm.atom("_NET_SUPPORTED");
    let names: [&'static str; 9] = [
        "_NET_WM_NAME",
        "_NET_CLOSE_WINDOW",
        "_NET_ACTIVE_WINDOW",
        "_NET_WM_STATE",
        "_NET_WM_STATE_FULLSCREEN",
        "_NET_WM_STATE_MAXIMIZED_HORZ",
        "_NET_WM_STATE_MAXIMIZED_VERT",
        "_NET_WORKAREA",
        "_NET_WM_PID",
    ];
    let atoms: Vec<Atom> = names.iter().map(|n| wm.atom(n)).collect();
    let _ = wm.conn.change_property32(
        PropMode::REPLACE,
        root,
        supported,
        AtomEnum::ATOM,
        &atoms,
    );
    let wa = wm.atom("_NET_WORKAREA");
    let _ = wm.conn.change_property32(
        PropMode::REPLACE,
        root,
        wa,
        AtomEnum::CARDINAL,
        &workarea(sw, sh),
    );
    // Marker so activate_by_class_or_pid knows a WM will honour
    // _NET_ACTIVE_WINDOW (otherwise it raises directly).
    let running = wm.atom("_CREATIVE_WM_RUNNING");
    let _ = wm.conn.change_property32(
        PropMode::REPLACE,
        root,
        running,
        AtomEnum::CARDINAL,
        &[1],
    );
    let _ = wm.conn.flush();
    wm.run();
    Ok(())
}

/// Set _CREATIVE_DESK on root (used by the shell / CLI).
pub fn set_desk_property(desk: usize) {
    if let Ok((conn, screen_num)) = x11rb::connect(None) {
        let root = conn.setup().roots[screen_num].root;
        if let Ok(cookie) = conn.intern_atom(false, b"_CREATIVE_DESK") {
            if let Ok(reply) = cookie.reply() {
                let _ = conn.change_property32(
                    PropMode::REPLACE,
                    root,
                    reply.atom,
                    AtomEnum::CARDINAL,
                    &[desk as u32],
                );
                let _ = conn.flush();
            }
        }
    }
}

pub fn get_desk_property() -> usize {
    if let Ok((conn, screen_num)) = x11rb::connect(None) {
        let root = conn.setup().roots[screen_num].root;
        if let Ok(cookie) = conn.intern_atom(false, b"_CREATIVE_DESK_CURRENT") {
            if let Ok(reply) = cookie.reply() {
                if let Ok(c) =
                    conn.get_property(false, root, reply.atom, AtomEnum::ANY, 0, 1)
                {
                    if let Ok(r) = c.reply() {
                        if r.value.len() >= 4 {
                            return u32::from_ne_bytes(r.value[..4].try_into().unwrap()) as usize;
                        }
                    }
                }
            }
        }
    }
    0
}

/// List managed-looking windows (title, class) for the Desks overview.
pub fn list_windows() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    if let Ok((conn, screen_num)) = x11rb::connect(None) {
        let root = conn.setup().roots[screen_num].root;
        if let Ok(cookie) = conn.query_tree(root) {
            if let Ok(reply) = cookie.reply() {
                for win in reply.children {
                    // frames have one child (the client); report client titles
                    if let Ok(c) = conn.query_tree(win) {
                        if let Ok(r) = c.reply() {
                            for child in r.children {
                                let title = get_title_conn(&conn, child);
                                if !title.is_empty() {
                                    out.push((child, title));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn get_title_conn(conn: &RustConnection, win: Window) -> String {
    for name in ["_NET_WM_NAME", "WM_NAME"] {
        if let Ok(cookie) = conn.intern_atom(false, name.as_bytes()) {
            if let Ok(reply) = cookie.reply() {
                if let Ok(c) =
                    conn.get_property(false, win, reply.atom, AtomEnum::ANY, 0, 256)
                {
                    if let Ok(r) = c.reply() {
                        if !r.value.is_empty() {
                            return String::from_utf8_lossy(&r.value).to_string();
                        }
                    }
                }
            }
        }
    }
    String::new()
}

pub fn activate_window(win: u32) {
    if let Ok((conn, screen_num)) = x11rb::connect(None) {
        let root = conn.setup().roots[screen_num].root;
        if let Ok(cookie) = conn.intern_atom(false, b"_NET_ACTIVE_WINDOW") {
            if let Ok(reply) = cookie.reply() {
                let ev = ClientMessageEvent {
                    response_type: CLIENT_MESSAGE_EVENT,
                    format: 32,
                    sequence: 0,
                    window: win,
                    type_: reply.atom,
                    data: [1, x11rb::CURRENT_TIME, 0, 0, 0].into(),
                };
                let _ = conn.send_event(
                    false,
                    root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    ev,
                );
                let _ = conn.flush();
            }
        }
    }
}

/// Screenshot of the root window to a PNG file. Returns path.
pub fn screenshot() -> Result<String, String> {
    let (conn, screen_num) =
        x11rb::connect(None).map_err(|e| e.to_string())?;
    let screen = &conn.setup().roots[screen_num];
    let (root, w, h) = (
        screen.root,
        screen.width_in_pixels as u32,
        screen.height_in_pixels as u32,
    );
    let reply = conn
        .get_image(ImageFormat::Z_PIXMAP, root, 0, 0, w as u16, h as u16, !0)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    let dir = crate::common::home().join("Pictures");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!(
        "screenshot-{}.png",
        crate::common::chrono_like_now().replace(':', "-")
    );
    let path = dir.join(&name);
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for px in reply.data.chunks_exact(4) {
        rgb.push(px[2]);
        rgb.push(px[1]);
        rgb.push(px[0]);
    }
    writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

/// Case-insensitive WM_CLASS substring match. WM_CLASS is
/// "instance\0class\0"; either part may match.
pub fn class_matches(wm_class: &str, hint: &str) -> bool {
    if hint.is_empty() {
        return false;
    }
    wm_class
        .to_lowercase()
        .contains(&hint.to_lowercase())
}

fn get_class_conn(conn: &RustConnection, win: Window) -> String {
    if let Ok(cookie) = conn.get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 256) {
        if let Ok(reply) = cookie.reply() {
            return String::from_utf8_lossy(&reply.value).replace('\0', " ");
        }
    }
    String::new()
}

fn get_pid_conn(conn: &RustConnection, win: Window) -> Option<u32> {
    let atom = conn
        .intern_atom(false, b"_NET_WM_PID")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let reply = conn
        .get_property(false, win, atom, AtomEnum::ANY, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    (reply.value.len() >= 4)
        .then(|| u32::from_ne_bytes(reply.value[..4].try_into().unwrap()))
}

/// Find a window by WM_CLASS substring or _NET_WM_PID and bring
/// it to front. Title is never used: Firefox's title is the page
/// title, so title search silently failed to raise it (v0.3.4).
/// Returns true only when a matching window was found and the
/// activation request was sent (or applied directly when no WM
/// is running to honour it).
pub fn activate_by_class_or_pid(class_hint: &str, pid: Option<u32>) -> bool {
    activate_match(class_hint, pid, None)
}

/// As activate_by_class_or_pid, plus an exact-title match used
/// only for AiOS's own apps (fixed titles). External apps must
/// never be matched by title.
pub fn activate_match(
    class_hint: &str,
    pid: Option<u32>,
    exact_title: Option<&str>,
) -> bool {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return false;
    };
    let root = conn.setup().roots[screen_num].root;
    // Candidate windows: top-level windows and their children
    // (our WM reparents clients into frame windows).
    let mut candidates: Vec<Window> = Vec::new();
    if let Ok(cookie) = conn.query_tree(root) {
        if let Ok(reply) = cookie.reply() {
            for win in reply.children {
                candidates.push(win);
                if let Ok(c) = conn.query_tree(win) {
                    if let Ok(r) = c.reply() {
                        candidates.extend(r.children);
                    }
                }
            }
        }
    }
    let mut found: Option<Window> = None;
    for win in candidates {
        let class = get_class_conn(&conn, win);
        if class.contains("creative-shell") || class.contains("creative-login") {
            continue;
        }
        let title = get_title_conn(&conn, win);
        if title == "デスクトップ" || title == "ログイン" {
            continue;
        }
        let pid_match = pid.is_some() && get_pid_conn(&conn, win) == pid;
        let title_match = exact_title.map(|t| title == t).unwrap_or(false);
        if pid_match || class_matches(&class, class_hint) || title_match {
            // Prefer a pid match over a class-only match: keep
            // scanning when this is class-only and a pid was given.
            if pid_match {
                found = Some(win);
                break;
            }
            if found.is_none() {
                found = Some(win);
            }
        }
    }
    let Some(win) = found else {
        return false;
    };
    // Is our WM running to honour _NET_ACTIVE_WINDOW (desk
    // switch, un-minimise, focus, raise)?
    let wm_running = conn
        .intern_atom(false, b"_CREATIVE_WM_RUNNING")
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|r| {
            conn.get_property(false, root, r.atom, AtomEnum::ANY, 0, 1)
                .ok()
                .and_then(|c| c.reply().ok())
        })
        .map(|r| r.value.len() >= 4)
        .unwrap_or(false);
    if wm_running {
        activate_window(win);
        true
    } else {
        // No WM: raise + focus directly (best effort, but only
        // report success when the requests were accepted).
        let raised = conn
            .configure_window(
                win,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            )
            .is_ok();
        let _ = conn.map_window(win);
        let _ = conn.set_input_focus(InputFocus::PARENT, win, x11rb::CURRENT_TIME);
        let _ = conn.flush();
        raised
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximised_leaves_toolchest_and_desks_visible() {
        // 1920x1080: Toolchest ends at x=210, Desks bar top at
        // y=1080-58. The maximised frame must start right of the
        // Toolchest and end above the Desks bar.
        let (x, y, w, h) = maximised_geom(1920, 1080);
        assert!(x - BORDER >= 210, "frame left {} covers Toolchest", x - BORDER);
        assert!(
            y + h + BORDER <= 1080 - 58,
            "frame bottom {} covers Desks bar",
            y + h + BORDER
        );
        assert_eq!(workarea(1920, 1080), [224, 0, 1920 - 224, 1080 - 72]);
    }

    #[test]
    fn maximised_small_screen_stays_usable() {
        let (_x, _y, w, h) = maximised_geom(800, 480);
        assert!(w >= 700 && h >= 380);
    }

    #[test]
    fn class_matching() {
        assert!(class_matches("Navigator firefox-esr", "firefox"));
        assert!(class_matches("firefox Firefox", "FIREFOX"));
        assert!(class_matches("creative-fm creative-fm", "creative-fm"));
        assert!(!class_matches("Alacritty Alacritty", "firefox"));
        assert!(!class_matches("", "firefox"));
        assert!(!class_matches("firefox", ""));
    }
}
