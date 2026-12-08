//! The window up before the mailbox is: the session opens on its own
//! thread while the frame shows its progress, and the ready
//! [`Gui`] takes over the moment it lands.
//!
//! Hosted or not. `rmut-egui` owns its window and closes it when rmut
//! quits; a host that puts rmut in a part of its own window
//! ([`Boot::frame_hosted`]) is told instead, and decides.

use anyhow::Result;
use eframe::egui;

use crate::app::Gui;

/// What the opening thread sends the window while it waits.
pub enum OpenEvent {
    Progress(String),
    Done(Box<Result<(rmut_session::Session, Vec<String>)>>),
}

/// The flags that shape the first screen, kept until the session
/// lands so [`ready_gui`] can finish the boot either way.
#[derive(Default)]
pub struct Plan {
    pub read_only: bool,
    pub commands: Vec<String>,
    pub postponed: bool,
    pub folders: bool,
    pub config_warning: Option<String>,
    /// A mailto: URL given where a mailbox goes: the draft it
    /// describes, started once the mailbox is open.
    pub mailto: Option<Box<rmut_core::mailto::Mailto>>,
}

/// The session into its window: warnings said, -e commands run,
/// -p / -y opening what they name, a mailto: URL its draft.
pub fn ready_gui(session: rmut_session::Session, warnings: Vec<String>, plan: &Plan) -> Gui {
    let mut app = Gui::new(session, warnings, plan.read_only);
    if let Some(warning) = &plan.config_warning {
        app.note(warning.clone());
    }
    for command in &plan.commands {
        app.run_startup_command(command);
    }
    if let Some(mailto) = &plan.mailto {
        app.start_mailto(mailto);
    } else if plan.postponed {
        app.open_postponed();
    } else if plan.folders {
        app.open_folder_browser();
    }
    // A first start learns the addresses Tab completes (R135).
    app.session.learn_on_first_start();
    // And offers a welcome; an update, what is new (R140).
    app.intro = crate::app::guide::intro_now(&app.session.config);
    app
}

/// The configuration a window reads: the config file with its folders
/// expanded, what the Preferences dialog saved over `[gui]`, and the
/// window's own say over `[pager] html`, so the checkbox can differ
/// from the terminal's setting. The warning is the config file's.
pub fn load_config() -> (rmut_core::config::Config, Option<String>) {
    let (mut config, warning) = rmut_core::config::load_default();
    config.expand_folders();
    crate::app::load_gui_overlay(&mut config);
    if config.gui.html.is_some() {
        config.pager.html = config.gui.html.clone();
    }
    (config, warning)
}

pub enum Boot {
    Opening {
        spec: String,
        rx: std::sync::mpsc::Receiver<OpenEvent>,
        /// The newest progress line, under the spinner.
        last: String,
        plan: Plan,
        failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        /// The config's `[gui]` section: the boot screen wears the
        /// look the window will.
        gui: rmut_core::config::Gui,
    },
    Ready(Box<Gui>),
    /// The open failed: the error stays on screen until the window
    /// closes, and the exit code says failure.
    Failed {
        error: String,
        gui: rmut_core::config::Gui,
    },
}

impl Boot {
    /// Start opening `spec` on a thread of its own, waking `ctx` with
    /// each piece of progress. `failed` is set if the open fails, for
    /// an exit code to say so after the window is gone.
    pub fn open(
        spec: String,
        config: rmut_core::config::Config,
        plan: Plan,
        failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ctx: &egui::Context,
    ) -> Boot {
        let gui = config.gui.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let progress_tx = tx.clone();
        let wake = ctx.clone();
        let progress_wake = wake.clone();
        let spec_for_thread = spec.clone();
        std::thread::spawn(move || {
            let progress: rmut_core::remote::Progress = Box::new(move |msg| {
                let _ = progress_tx.send(OpenEvent::Progress(msg.to_string()));
                progress_wake.request_repaint();
            });
            let result = rmut_session::Session::open_spec(&spec_for_thread, config, progress);
            let _ = tx.send(OpenEvent::Done(Box::new(result)));
            wake.request_repaint();
        });
        Boot::Opening {
            spec,
            rx,
            last: String::new(),
            plan,
            failed,
            gui,
        }
    }

    /// [`Boot::open`] for a mailbox that may not have been found: with
    /// none, the window opens on the reason, as a failed open does,
    /// rather than leave a desktop start with no window at all (R143).
    pub fn start(
        spec: Result<String>,
        config: rmut_core::config::Config,
        plan: Plan,
        failed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ctx: &egui::Context,
    ) -> Boot {
        match spec {
            Ok(spec) => Boot::open(spec, config, plan, failed, ctx),
            Err(err) => {
                eprintln!("rmut-egui: {err:#}");
                failed.store(true, std::sync::atomic::Ordering::Relaxed);
                Boot::Failed {
                    error: format!("{err:#}"),
                    gui: config.gui,
                }
            }
        }
    }

    /// One frame of a window of rmut's own, closed when rmut is done.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        // The title bar's close button (Alt+F4, the window manager)
        // asks what q asks; the window stays while the question is
        // up. A close rmut sent itself finds `quit` set and goes.
        if ui.ctx().input(|i| i.viewport().close_requested())
            && let Boot::Ready(gui) = self
            && !gui.close_requested()
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.step(ui, None) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// One frame inside a host's window. The host says which keys are
    /// rmut's - `events` is empty when rmut does not have its focus -
    /// and keeps the window-wide things for itself: zoom, egui's focus,
    /// the visuals. `true` means rmut is done and asks to be closed.
    pub fn frame_hosted(&mut self, ui: &mut egui::Ui, events: &[egui::Event]) -> bool {
        self.step(ui, Some(events))
    }

    /// The session, once there is one.
    pub fn gui(&self) -> Option<&Gui> {
        match self {
            Boot::Ready(gui) => Some(gui),
            _ => None,
        }
    }

    pub fn gui_mut(&mut self) -> Option<&mut Gui> {
        match self {
            Boot::Ready(gui) => Some(gui),
            _ => None,
        }
    }

    /// On the way out: whatever is still inside its `$undo_send`
    /// window goes now, since quitting is not cancelling, and so does
    /// the sync; the parts viewers still have open are removed. The
    /// window is closing, so trouble lands on stderr, as the TUI's
    /// exit does. Safe to call again: a second time finds nothing.
    pub fn flush(&mut self) {
        use std::io::Write as _;
        if let Boot::Ready(gui) = self {
            // Preferences changed and the window closed with the dialog
            // still up: they are kept as a close would keep them.
            gui.save_prefs_if_changed();
            for note in gui.session.flush_on_exit() {
                // Not eprintln: this runs in Drop too, and a closed
                // stderr must not turn the exit into a panic.
                let _ = writeln!(std::io::stderr(), "rmut-egui: {note}");
            }
            gui.discard_viewer_files();
        }
    }

    fn step(&mut self, ui: &mut egui::Ui, hosted: Option<&[egui::Event]>) -> bool {
        // SIGTERM or SIGHUP (a logout) leaves the way q does, in any
        // state, when the binary installed the handler.
        if rmut_front::signals::caught() {
            // Not a question: the signal has decided.
            if let Boot::Ready(gui) = self {
                gui.quit = true;
            }
            self.flush();
            return true;
        }
        // Whatever the opening thread reported since last frame.
        let mut done = None;
        if let Boot::Opening { rx, last, .. } = &mut *self {
            while let Ok(event) = rx.try_recv() {
                match event {
                    OpenEvent::Progress(msg) => *last = msg,
                    OpenEvent::Done(result) => {
                        done = Some(*result);
                        break;
                    }
                }
            }
        }
        if let Some(result) = done {
            // Taken out field by field: Boot has a Drop, so it cannot
            // be pulled apart by a move.
            if let Boot::Opening {
                plan, failed, gui, ..
            } = self
            {
                let (plan, failed, gui_config) =
                    (std::mem::take(plan), failed.clone(), std::mem::take(gui));
                match result {
                    Ok((session, warnings)) => {
                        let mut gui = ready_gui(session, warnings, &plan);
                        if hosted.is_some() {
                            gui.set_hosted();
                        }
                        *self = Boot::Ready(Box::new(gui));
                    }
                    Err(err) => {
                        eprintln!("rmut-egui: {err:#}");
                        failed.store(true, std::sync::atomic::Ordering::Relaxed);
                        *self = Boot::Failed {
                            error: format!("{err:#}"),
                            gui: gui_config,
                        };
                    }
                }
            }
        }
        // A key that closes the boot screen: the window's own, or the
        // ones the host handed over.
        let pressed = |ui: &egui::Ui, keys: &[egui::Key]| {
            match hosted {
            Some(events) => events.iter().any(|event| {
                matches!(event, egui::Event::Key { key, pressed: true, .. } if keys.contains(key))
            }),
            None => ui.input(|i| keys.iter().any(|key| i.key_pressed(*key))),
        }
        };
        match self {
            Boot::Ready(gui) => {
                match hosted {
                    Some(events) => gui.frame_hosted(ui, events),
                    None => gui.frame(ui),
                }
                if gui.quit {
                    self.flush();
                    return true;
                }
                false
            }
            Boot::Opening {
                spec, last, gui, ..
            } => {
                let close = pressed(ui, &[egui::Key::Escape, egui::Key::Q]);
                let look = boot_look(ui, gui, hosted.is_some());
                let (spec, last) = (spec.clone(), last.clone());
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(look.canvas))
                    .show(ui, |ui| match look.modern {
                        true => boot_card(ui, &look, |ui| {
                            ui.add(egui::Spinner::new().size(22.0).color(look.accent));
                            ui.add_space(look.space[1]);
                            ui.label(
                                egui::RichText::new(format!("Opening {spec}"))
                                    .size(15.0)
                                    .color(look.text),
                            );
                            if !last.is_empty() {
                                ui.label(
                                    egui::RichText::new(last.as_str())
                                        .size(13.0)
                                        .color(look.weak),
                                );
                            }
                        }),
                        false => {
                            ui.vertical_centered(|ui| {
                                ui.add_space(ui.available_height() * 0.4);
                                ui.spinner();
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(format!("opening {spec}"))
                                        .monospace()
                                        .color(look.text),
                                );
                                if !last.is_empty() {
                                    ui.label(
                                        egui::RichText::new(last.as_str())
                                            .monospace()
                                            .color(look.text),
                                    );
                                }
                            });
                        }
                    });
                // Keep the spinner turning between the thread's wakes.
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(120));
                close
            }
            Boot::Failed { error, gui } => {
                let error = error.clone();
                let close = pressed(ui, &[egui::Key::Escape, egui::Key::Q, egui::Key::Enter]);
                let look = boot_look(ui, gui, hosted.is_some());
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(look.canvas))
                    .show(ui, |ui| match look.modern {
                        true => boot_card(ui, &look, |ui| {
                            if look.faces {
                                ui.label(
                                    egui::RichText::new(crate::look::icon::WARNING)
                                        .font(egui::FontId::new(
                                            28.0,
                                            egui::FontFamily::Name(crate::look::ICONS.into()),
                                        ))
                                        .color(look.error),
                                );
                            }
                            ui.label(
                                egui::RichText::new("The mailbox did not open")
                                    .size(16.0)
                                    .color(look.text),
                            );
                            ui.add_space(look.space[0]);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(error.as_str())
                                        .size(13.0)
                                        .color(look.error),
                                )
                                .wrap(),
                            );
                            ui.add_space(look.space[1]);
                            ui.label(
                                egui::RichText::new("q closes the window")
                                    .size(12.5)
                                    .color(look.weak),
                            );
                        }),
                        false => {
                            ui.vertical_centered(|ui| {
                                ui.add_space(ui.available_height() * 0.4);
                                ui.label(
                                    egui::RichText::new(format!("rmut-egui: {error}"))
                                        .monospace()
                                        .color(egui::Color32::from_rgb(0xff, 0x5c, 0x5c)),
                                );
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new("q closes")
                                        .monospace()
                                        .color(egui::Color32::from_rgb(0x7f, 0x7f, 0x7f)),
                                );
                            });
                        }
                    });
                // Nothing else wakes this screen; a signal should.
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs(1));
                close
            }
        }
    }
}

/// The boot screen's look: the window's, from the `[gui]` section. In
/// a window of rmut's own the modern look's fonts go in here already,
/// so the first frames wear them too; a host keeps its own.
fn boot_look(ui: &egui::Ui, gui: &rmut_core::config::Gui, hosted: bool) -> crate::look::Look {
    let system_dark = ui.ctx().system_theme().map(|t| t == egui::Theme::Dark);
    let set = gui.background.is_some() || gui.foreground.is_some();
    let canvas = set.then(|| boot_canvas_of(gui));
    let mut look = crate::look::Look::of_gui(gui, system_dark, canvas);
    let has_faces = |ui: &egui::Ui| {
        ui.ctx().fonts(|f| {
            f.definitions()
                .families
                .contains_key(&egui::FontFamily::Name(crate::look::BOLD.into()))
        })
    };
    if look.modern && !hosted && !has_faces(ui) {
        crate::app::install_fonts(ui.ctx(), gui);
    }
    look.faces = !hosted && has_faces(ui);
    look
}

/// The modern boot screen: a card in the middle of the canvas, the
/// window's name over what `content` says.
fn boot_card(ui: &mut egui::Ui, look: &crate::look::Look, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space((ui.available_height() * 0.3).max(0.0));
    ui.vertical_centered(|ui| {
        egui::Frame::new()
            .fill(look.raised)
            .stroke(egui::Stroke::new(1.0, look.border))
            .corner_radius(egui::CornerRadius::same((look.radius * 2.0) as u8))
            .inner_margin(egui::Margin::symmetric(32, 24))
            .shadow(egui::epaint::Shadow {
                offset: [0, 8],
                blur: 28,
                spread: 0,
                color: egui::Color32::from_black_alpha(if look.dark { 140 } else { 40 }),
            })
            .show(ui, |ui| {
                ui.set_max_width(460.0);
                ui.vertical_centered(|ui| {
                    if look.faces {
                        ui.label(
                            egui::RichText::new(crate::look::icon::ENVELOPE_OPEN)
                                .font(egui::FontId::new(
                                    32.0,
                                    egui::FontFamily::Name(crate::look::ICONS.into()),
                                ))
                                .color(look.accent),
                        );
                    }
                    ui.label(
                        egui::RichText::new("rmut")
                            .font(egui::FontId::new(
                                22.0,
                                match look.faces {
                                    true => egui::FontFamily::Name(crate::look::BOLD.into()),
                                    false => egui::FontFamily::Proportional,
                                },
                            ))
                            .color(look.text),
                    );
                    ui.add_space(look.space[2]);
                    content(ui);
                });
            });
    });
}

/// However the window goes (q, the title bar's close button, Alt+F4,
/// the window manager, a host dropping it), the way out runs: eframe
/// closes the window without asking the app, and held mail went with
/// it.
impl Drop for Boot {
    fn drop(&mut self) {
        self.flush();
    }
}

/// The window of rmut's own: [`Boot`] in it, and its size remembered
/// from one run to the next ([`crate::geometry`]). A host keeps its
/// own window and drives `Boot` without this.
pub struct Window {
    boot: Boot,
    geometry: crate::geometry::Tracker,
}

impl Window {
    /// `saved`: the size this run opens at, if one was remembered;
    /// None, and the first frame sizes the window to its monitor.
    pub fn new(boot: Boot, saved: Option<crate::geometry::Geometry>) -> Window {
        Window {
            boot,
            geometry: crate::geometry::Tracker::new(saved),
        }
    }

    /// The size to open at next time, kept once, however the window
    /// goes.
    fn remember(&mut self) {
        if let Some(seen) = std::mem::take(&mut self.geometry).seen() {
            crate::geometry::save(seen);
        }
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let info = ctx.input(|i| i.viewport().clone());
        let inner = ctx.content_rect().size();
        for command in self.geometry.observe(&info, inner, ctx.zoom_factor()) {
            ctx.send_viewport_cmd(command);
        }
        self.boot.frame(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.remember();
        self.boot.flush();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.remember();
    }
}

impl eframe::App for Boot {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    /// eframe's own word that the window is going, whichever way; the
    /// Drop above covers a host that drops rmut without it.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush();
    }
}

/// The boot screen's ground: the `[gui]` canvas pair where it is
/// `#rrggbb`, the built-in dark pair otherwise (named colors wait
/// for the real theme, seconds away).
pub fn boot_canvas(config: &rmut_core::config::Config) -> (egui::Color32, egui::Color32) {
    boot_canvas_of(&config.gui)
}

/// [`boot_canvas`] from the `[gui]` section alone.
fn boot_canvas_of(gui: &rmut_core::config::Gui) -> (egui::Color32, egui::Color32) {
    let pick = |name: &Option<String>, fallback| {
        name.as_deref()
            .and_then(rmut_front::style::parse_color)
            .and_then(|c| match c {
                rmut_front::style::Color::Rgb(r, g, b) => Some(egui::Color32::from_rgb(r, g, b)),
                _ => None,
            })
            .unwrap_or(fallback)
    };
    (
        pick(&gui.background, crate::paint::BG),
        pick(&gui.foreground, crate::paint::FG),
    )
}

/// The mailbox to open when none is named: the configured ones, then
/// $MAIL, ~/Maildir, ~/Mail and the spool, the terminal's own answer.
pub fn default_mailbox(config: &rmut_core::config::Config) -> Result<String> {
    default_mailbox_in(config, &rmut_front::start::MailEnv::current())
}

fn default_mailbox_in(
    config: &rmut_core::config::Config,
    env: &rmut_front::start::MailEnv,
) -> Result<String> {
    rmut_front::start::find_default_mailbox(config, env, "rmut-egui").map_err(anyhow::Error::msg)
}

#[cfg(test)]
mod mailbox_tests {
    use super::*;

    /// With nothing configured the window looks where the terminal
    /// does ($MAIL, ~/Maildir, ~/Mail, the spool), as rmut-egui.1 says.
    #[test]
    fn with_nothing_configured_the_window_finds_a_maildir() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(home.join("Maildir").join(sub)).unwrap();
        }
        let env = rmut_front::start::MailEnv {
            home: Some(home.clone()),
            mail: None,
            user: None,
        };
        let cfg = rmut_core::config::Config::default();
        assert_eq!(
            default_mailbox_in(&cfg, &env).unwrap(),
            home.join("Maildir").display().to_string()
        );
    }
}
