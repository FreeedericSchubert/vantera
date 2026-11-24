//! Keyboard shortcuts: the commands, their default keys, the user's own keys (saved next to the
//! theme file) and the "Keyboard Shortcuts" dialog where they are changed.

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText};
use std::path::PathBuf;

/// Everything a key can be bound to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cmd {
    Undo,
    Redo,
    Delete,
    NewWorkbook,
    NewProject,
    Open,
    Save,
    SaveAs,
    Import,
    SetValues,
    NonlinearFit,
    CloseTab,
    NextTab,
    PrevTab,
    Rescale,
    ExportPng,
    Fullscreen,
    Shortcuts,
    ToggleTheme,
    OpenAfm,
    GraphProps,
    Quit,
}

impl Cmd {
    pub const ALL: [Cmd; 22] = [
        Cmd::Undo,
        Cmd::Redo,
        Cmd::Delete,
        Cmd::NewWorkbook,
        Cmd::NewProject,
        Cmd::Open,
        Cmd::Save,
        Cmd::SaveAs,
        Cmd::Import,
        Cmd::SetValues,
        Cmd::NonlinearFit,
        Cmd::CloseTab,
        Cmd::NextTab,
        Cmd::PrevTab,
        Cmd::Rescale,
        Cmd::ExportPng,
        Cmd::Fullscreen,
        Cmd::Shortcuts,
        Cmd::ToggleTheme,
        Cmd::OpenAfm,
        Cmd::GraphProps,
        Cmd::Quit,
    ];

    /// Name used in the saved file.
    pub fn id(self) -> &'static str {
        match self {
            Cmd::Undo => "undo",
            Cmd::Redo => "redo",
            Cmd::Delete => "delete",
            Cmd::NewWorkbook => "new_workbook",
            Cmd::NewProject => "new_project",
            Cmd::Open => "open",
            Cmd::Save => "save",
            Cmd::SaveAs => "save_as",
            Cmd::Import => "import",
            Cmd::SetValues => "set_values",
            Cmd::NonlinearFit => "nonlinear_fit",
            Cmd::CloseTab => "close_tab",
            Cmd::NextTab => "next_tab",
            Cmd::PrevTab => "prev_tab",
            Cmd::Rescale => "rescale",
            Cmd::ExportPng => "export_png",
            Cmd::Fullscreen => "fullscreen",
            Cmd::Shortcuts => "shortcuts",
            Cmd::ToggleTheme => "toggle_theme",
            Cmd::OpenAfm => "open_afm",
            Cmd::GraphProps => "graph_props",
            Cmd::Quit => "quit",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Cmd::Undo => "Undo",
            Cmd::Redo => "Redo",
            Cmd::Delete => "Delete selected item (project panel)",
            Cmd::NewWorkbook => "New Workbook",
            Cmd::NewProject => "New Project",
            Cmd::Open => "Open…",
            Cmd::Save => "Save Project",
            Cmd::SaveAs => "Save Project As…",
            Cmd::Import => "Import ASCII / CSV…",
            Cmd::SetValues => "Set Column Values…",
            Cmd::NonlinearFit => "Nonlinear Curve Fit…",
            Cmd::CloseTab => "Close tab",
            Cmd::NextTab => "Next tab",
            Cmd::PrevTab => "Previous tab",
            Cmd::Rescale => "Rescale graph to show all",
            Cmd::ExportPng => "Export graph as PNG…",
            Cmd::Fullscreen => "Full screen",
            Cmd::Shortcuts => "Keyboard Shortcuts…",
            Cmd::ToggleTheme => "Switch light / dark look",
            Cmd::OpenAfm => "Open AFM / microscopy image…",
            Cmd::GraphProps => "Graph axes…",
            Cmd::Quit => "Exit",
        }
    }

    /// The usual key for it (common desktop conventions; Ctrl+3, Ctrl+Q and Ctrl+Y as in common plotting programs).
    pub fn default_bind(self) -> Option<KeyboardShortcut> {
        let c = Modifiers::COMMAND;
        let cs = Modifiers::COMMAND | Modifiers::SHIFT;
        let k = |m, key| Some(KeyboardShortcut::new(m, key));
        match self {
            Cmd::Undo => k(c, Key::Z),
            Cmd::Redo => k(cs, Key::Z),
            Cmd::Delete => k(Modifiers::NONE, Key::Delete),
            Cmd::NewWorkbook => k(c, Key::N),
            Cmd::NewProject => k(cs, Key::N),
            Cmd::Open => k(c, Key::O),
            Cmd::Save => k(c, Key::S),
            Cmd::SaveAs => k(cs, Key::S),
            Cmd::Import => k(c, Key::Num3),
            // ⌘Q quits every Mac app, so Set Column Values stays on the Control key there.
            Cmd::SetValues => k(if cfg!(target_os = "macos") { Modifiers::CTRL } else { c }, Key::Q),
            Cmd::NonlinearFit => k(c, Key::Y),
            Cmd::CloseTab => k(c, Key::W),
            // Ctrl+Tab is the Control key on macOS too
            Cmd::NextTab => k(if cfg!(target_os = "macos") { Modifiers::CTRL } else { c }, Key::Tab),
            Cmd::PrevTab => k(if cfg!(target_os = "macos") { Modifiers::CTRL } else { c } | Modifiers::SHIFT, Key::Tab),
            Cmd::Rescale => k(c, Key::R),
            Cmd::ExportPng => k(c, Key::E),
            Cmd::Fullscreen => k(Modifiers::NONE, Key::F11),
            Cmd::Shortcuts => k(Modifiers::NONE, Key::F1),
            Cmd::ToggleTheme | Cmd::OpenAfm | Cmd::GraphProps | Cmd::Quit => None,
        }
    }

    /// Commands that act on the project and must wait while a text field or a dialog is open.
    pub fn editing(self) -> bool {
        matches!(self, Cmd::Undo | Cmd::Redo | Cmd::Delete | Cmd::CloseTab | Cmd::NextTab | Cmd::PrevTab)
    }
}

/// The current key for every command.
#[derive(Clone)]
pub struct Bindings {
    pub keys: Vec<(Cmd, Option<KeyboardShortcut>)>,
}

impl Default for Bindings {
    fn default() -> Self {
        Bindings { keys: Cmd::ALL.iter().map(|&c| (c, c.default_bind())).collect() }
    }
}

impl Bindings {
    pub fn get(&self, c: Cmd) -> Option<KeyboardShortcut> {
        self.keys.iter().find(|(k, _)| *k == c).and_then(|(_, b)| *b)
    }

    pub fn set(&mut self, c: Cmd, b: Option<KeyboardShortcut>) {
        // one key does one thing: take it away from any other command first
        if let Some(b) = b {
            for (_, other) in self.keys.iter_mut() {
                if other.is_some_and(|o| same(o, b)) {
                    *other = None;
                }
            }
        }
        if let Some(slot) = self.keys.iter_mut().find(|(k, _)| *k == c) {
            slot.1 = b;
        }
    }

    /// Menu text for a command's key, or "" when it has none.
    pub fn text(&self, ctx: &egui::Context, c: Cmd) -> String {
        self.get(c).map(|b| ctx.format_shortcut(&b)).unwrap_or_default()
    }

    /// Only the keys that differ from the defaults are written.
    pub fn to_text(&self) -> String {
        let mut out = String::from("# Vantera keyboard shortcuts: command = keys (empty = none)\n");
        for &(c, b) in &self.keys {
            let same_as_default = match (b, c.default_bind()) {
                (Some(x), Some(y)) => same(x, y),
                (None, None) => true,
                _ => false,
            };
            if !same_as_default {
                out.push_str(&format!("{} = {}\n", c.id(), b.map(format_bind).unwrap_or_default()));
            }
        }
        out
    }

    pub fn from_text(text: &str) -> Self {
        let mut b = Bindings::default();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let Some((id, keys)) = line.split_once('=') else { continue };
            let Some(c) = Cmd::ALL.iter().copied().find(|c| c.id() == id.trim()) else { continue };
            let keys = keys.trim();
            if keys.is_empty() {
                b.set(c, None);
            } else if let Some(k) = parse_bind(keys) {
                b.set(c, Some(k));
            }
        }
        b
    }

    pub fn load() -> Self {
        keys_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Bindings::from_text(&t)).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let f = keys_file().ok_or("no settings folder")?;
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(f, self.to_text()).map_err(|e| e.to_string())
    }

    /// Find which command (if any) the key presses of this frame ask for, and take that press out of
    /// the input so the widgets below don't see it too. Modifiers must match exactly.
    pub fn take_pressed(&self, ctx: &egui::Context, allowed: impl Fn(Cmd) -> bool) -> Vec<Cmd> {
        let mut hits = vec![];
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let egui::Event::Key { key, pressed: true, modifiers, .. } = e else { return true };
                for &(c, b) in &self.keys {
                    if let Some(b) = b
                        && b.logical_key == *key
                        && mods_match(*modifiers, b.modifiers)
                        && allowed(c)
                    {
                        hits.push(c);
                        return false;
                    }
                }
                true
            });
        });
        hits
    }
}

fn same(a: KeyboardShortcut, b: KeyboardShortcut) -> bool {
    a.logical_key == b.logical_key && mods_match(a.modifiers, b.modifiers) && mods_match(b.modifiers, a.modifiers)
}

/// Exact match: Shift and Alt must be the same, Ctrl/⌘ handled the egui way.
fn mods_match(pressed: Modifiers, pattern: Modifiers) -> bool {
    pressed.shift == pattern.shift && pressed.alt == pattern.alt && pressed.cmd_ctrl_matches(pattern)
}

/// Where the user's keys are kept: beside the light/dark choice.
fn keys_file() -> Option<PathBuf> {
    super::theme_file().map(|f| f.with_file_name("keys"))
}

/// "Ctrl+Shift+Z": Ctrl means ⌘ on macOS, as the menus show it ("MacCtrl" is the Mac's Control key).
pub fn format_bind(b: KeyboardShortcut) -> String {
    let m = b.modifiers;
    let mut parts: Vec<&str> = vec![];
    if m.mac_cmd || m.command {
        parts.push("Ctrl");
    } else if m.ctrl {
        parts.push(if cfg!(target_os = "macos") { "MacCtrl" } else { "Ctrl" });
    }
    if m.command && m.ctrl && cfg!(target_os = "macos") {
        parts.push("MacCtrl");
    }
    if m.alt {
        parts.push("Alt");
    }
    if m.shift {
        parts.push("Shift");
    }
    let mut s = parts.join("+");
    if !s.is_empty() {
        s.push('+');
    }
    s.push_str(b.logical_key.name());
    s
}

pub fn parse_bind(text: &str) -> Option<KeyboardShortcut> {
    let parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let (key, mods) = parts.split_last()?;
    let mut m = Modifiers::NONE;
    for p in mods {
        match p.to_lowercase().as_str() {
            "ctrl" | "cmd" | "command" | "strg" => m = m | Modifiers::COMMAND,
            "macctrl" => m = m | Modifiers::CTRL,
            "shift" => m = m | Modifiers::SHIFT,
            "alt" | "option" => m = m | Modifiers::ALT,
            _ => return None,
        }
    }
    let key = Key::from_name(key).or_else(|| Key::from_name(&key.to_uppercase()))?;
    Some(KeyboardShortcut::new(m, key))
}

/// State of the Keyboard Shortcuts dialog.
#[derive(Default)]
pub struct KeysDialog {
    /// Waiting for the next key press for this command.
    pub capture: Option<Cmd>,
    pub note: String,
}

impl KeysDialog {
    /// While a key is being recorded: take the next press and bind it (Esc cancels).
    pub fn capture_key(&mut self, ctx: &egui::Context, binds: &mut Bindings) {
        let Some(c) = self.capture else { return };
        let mut got = None;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if got.is_none() => {
                    got = Some(KeyboardShortcut::new(*modifiers, *key));
                    false
                }
                egui::Event::Key { .. } | egui::Event::Text(_) => false,
                _ => true,
            });
        });
        let Some(mut k) = got else { return };
        self.capture = None;
        if k.logical_key == Key::Escape && k.modifiers.is_none() {
            self.note = "Nothing changed.".into();
            return;
        }
        // keep only Ctrl/⌘, Shift, Alt in the egui form that matches on every platform
        let m = k.modifiers;
        let mut clean = Modifiers::NONE;
        if m.command {
            clean = clean | Modifiers::COMMAND;
        }
        if m.ctrl && cfg!(target_os = "macos") {
            clean = clean | Modifiers::CTRL;
        }
        if m.shift {
            clean = clean | Modifiers::SHIFT;
        }
        if m.alt {
            clean = clean | Modifiers::ALT;
        }
        k.modifiers = clean;
        let taken: Vec<Cmd> =
            binds.keys.iter().filter(|(o, b)| *o != c && b.is_some_and(|b| same(b, k))).map(|(o, _)| *o).collect();
        binds.set(c, Some(k));
        self.note = match taken.first() {
            Some(o) => format!("{} now does \"{}\" (it was on \"{}\").", ctx.format_shortcut(&k), c.label(), o.label()),
            None => format!("{} now does \"{}\".", ctx.format_shortcut(&k), c.label()),
        };
        let _ = binds.save();
    }

    /// The dialog body; returns false when it is closed.
    pub fn ui(&mut self, ui: &mut egui::Ui, binds: &mut Bindings) -> bool {
        let mut keep = true;
        ui.label(RichText::new("Click Change, then press the new key combination (Esc cancels).").color(super::c_muted()));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            egui::Grid::new("keys_grid").num_columns(4).spacing([14.0, 6.0]).striped(true).show(ui, |ui| {
                for c in Cmd::ALL {
                    ui.label(c.label());
                    let text = if self.capture == Some(c) {
                        RichText::new("press a key…").color(super::c_accent()).strong()
                    } else {
                        match binds.get(c) {
                            Some(b) => RichText::new(ui.ctx().format_shortcut(&b)).monospace(),
                            None => RichText::new("—").color(super::c_muted()),
                        }
                    };
                    ui.label(text);
                    if ui.button("Change").clicked() {
                        self.capture = Some(c);
                        self.note.clear();
                    }
                    if ui.add_enabled(binds.get(c).is_some(), egui::Button::new("Clear")).clicked() {
                        binds.set(c, None);
                        let _ = binds.save();
                    }
                    ui.end_row();
                }
            });
        });
        if !self.note.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(&self.note).color(super::c_muted()));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if super::primary(ui, "Close").clicked() {
                keep = false;
            }
            if ui.button("Reset all to defaults").clicked() {
                *binds = Bindings::default();
                let _ = binds.save();
                self.note = "All keys are back to their defaults.".into();
            }
        });
        keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_text_round_trip() {
        for c in Cmd::ALL {
            if let Some(b) = c.default_bind() {
                let t = format_bind(b);
                let back = parse_bind(&t).unwrap_or_else(|| panic!("can't read back {t}"));
                assert!(same(b, back), "{t}");
            }
        }
        assert!(parse_bind("Ctrl+Shift+z").is_some());
        assert!(parse_bind("Hyper+Z").is_none());
    }

    #[test]
    fn custom_keys_survive_saving() {
        let mut b = Bindings::default();
        b.set(Cmd::ToggleTheme, parse_bind("Ctrl+Alt+D"));
        b.set(Cmd::Undo, parse_bind("Ctrl+Y")); // takes Ctrl+Y away from the fit
        b.set(Cmd::Fullscreen, None);
        let back = Bindings::from_text(&b.to_text());
        assert!(same(back.get(Cmd::ToggleTheme).unwrap(), parse_bind("Ctrl+Alt+D").unwrap()));
        assert!(same(back.get(Cmd::Undo).unwrap(), parse_bind("Ctrl+Y").unwrap()));
        assert!(back.get(Cmd::NonlinearFit).is_none());
        assert!(back.get(Cmd::Fullscreen).is_none());
    }

    #[test]
    fn exact_modifiers() {
        let z = Modifiers::COMMAND;
        let zs = Modifiers::COMMAND | Modifiers::SHIFT;
        assert!(mods_match(z, Modifiers::COMMAND));
        assert!(!mods_match(zs, Modifiers::COMMAND));
        assert!(mods_match(zs, zs));
        assert!(!mods_match(z, Modifiers::NONE));
    }
}
