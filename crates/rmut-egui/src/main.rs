//! rmut in a window. The same session, the same keys, the same
//! muttrc; egui instead of a terminal. What needs a terminal (send
//! mode, -z/-Z scripting) stays with `rmut` and is refused here.

use anyhow::{Result, bail};
use rmut_egui::{Boot, Plan, app, boot, rmut_session};

const USAGE: &str =
    "usage: rmut-egui [-R] [-y] [-p] [-z|-Z] [-e CMD]... [-f MAILBOX | mailbox | mailto:URL]";

struct Cli {
    spec: Option<String>,
    read_only: bool,
    folders: bool,
    exit_if_empty: bool,
    exit_unless_new: bool,
    commands: Vec<String>,
    postponed: bool,
    /// A mailto: URL where the mailbox goes: the desktop's mail
    /// handler hands one over, and the window starts its draft.
    mailto: Option<rmut_egui::rmut_core::mailto::Mailto>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Cli> {
    let mut cli = Cli {
        spec: None,
        read_only: false,
        folders: false,
        exit_if_empty: false,
        exit_unless_new: false,
        commands: Vec::new(),
        postponed: false,
        mailto: None,
    };
    while let Some(arg) = args.next() {
        // A value-taking option, given as -f BOX or -fBOX.
        let mut value = |flag: &str, arg: &str| -> Result<String> {
            match arg.strip_prefix(flag).filter(|rest| !rest.is_empty()) {
                Some(rest) => Ok(rest.to_string()),
                None => args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("{flag} needs an argument\n{USAGE}")),
            }
        };
        match arg.as_str() {
            "-R" | "--read-only" => cli.read_only = true,
            "-y" => cli.folders = true,
            "-z" => cli.exit_if_empty = true,
            "-Z" => cli.exit_unless_new = true,
            "-h" | "--help" => bail!("{USAGE}"),
            "-V" | "--version" => {
                println!("rmut-egui {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "-s" | "-a" | "-c" | "-b" | "-i" | "--" => {
                bail!("send mode needs a terminal: use rmut {arg} ...")
            }
            "-p" => cli.postponed = true,
            _ if arg.starts_with("-e") => cli.commands.push(value("-e", &arg)?),
            _ if arg.starts_with("-f") => cli.spec = Some(value("-f", &arg)?),
            // A mailto: URL is a draft to start, not a mailbox: the
            // default mailbox opens under it.
            other if let Some(mailto) = rmut_egui::rmut_core::mailto::parse(other) => {
                cli.mailto = Some(mailto)
            }
            other if !other.starts_with('-') => cli.spec = Some(other.to_string()),
            other => bail!("unknown option {other}\n{USAGE}"),
        }
    }
    Ok(cli)
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rmut-egui: {err:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let cli = parse_args(std::env::args().skip(1))?;
    // The binary's to decide, not the library's: a host has its own.
    // Ctrl+C in the terminal it was started from is one of them.
    if let Err(err) = rmut_front::signals::install_with_interrupt() {
        eprintln!("rmut-egui: SIGTERM, SIGHUP and SIGINT not caught: {err}");
    }
    let (config, config_warning) = boot::load_config();
    // No mailbox found is said in the window, not only on a stderr
    // nobody sees from the desktop (R143); -z and -Z still give up.
    let spec = match cli.spec.clone() {
        Some(s) => Ok(s),
        None => boot::default_mailbox(&config),
    };
    let plan = Plan {
        read_only: cli.read_only,
        commands: cli.commands.clone(),
        postponed: cli.postponed,
        folders: cli.folders,
        config_warning,
        mailto: cli.mailto.clone().map(Box::new),
    };
    let gui_config = config.gui.clone();
    // -z / -Z answer through the exit code, window or no window:
    // they keep the blocking open (progress on stderr, as a script
    // expects). Everything else opens the window first and brings
    // the session up behind it.
    let spec = match (spec, cli.exit_if_empty || cli.exit_unless_new) {
        (Err(err), true) => return Err(err),
        (spec, _) => spec,
    };
    let ready: Option<app::Gui> = if let (Ok(name), true) =
        (&spec, cli.exit_if_empty || cli.exit_unless_new)
    {
        let progress: rmut_egui::rmut_core::remote::Progress =
            Box::new(|msg| eprintln!("rmut-egui: {msg}"));
        let (session, warnings) = rmut_session::Session::open_spec(name, config.clone(), progress)?;
        if cli.exit_if_empty && session.msgs.is_empty() {
            std::process::exit(1);
        }
        if cli.exit_unless_new && session.new_count() == 0 {
            std::process::exit(1);
        }
        Some(boot::ready_gui(session, warnings, &plan))
    } else {
        None
    };
    let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let failed_after = failed.clone();
    // The size the last run closed at, maximized if it was; the first
    // frame fits it to its monitor, or on a first run sizes it to it.
    let saved = rmut_egui::geometry::load();
    let options = eframe::NativeOptions {
        viewport: rmut_egui::geometry::builder(
            eframe::egui::ViewportBuilder::default().with_app_id("rmut-egui"),
            saved,
        ),
        ..Default::default()
    };
    eframe::run_native(
        "rmut",
        options,
        Box::new(move |cc| {
            // Ctrl+= / Ctrl+- / Ctrl+0: egui's own zoom, made sure of.
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = true);
            // The zoom the last run settled on.
            if let Some(zoom) = app::saved_zoom() {
                cc.egui_ctx.set_zoom_factor(zoom);
            }
            // image/* parts decode through egui's loaders.
            egui_extras::install_image_loaders(&cc.egui_ctx);
            app::install_fonts(&cc.egui_ctx, &gui_config);
            let boot = match ready {
                Some(gui) => Boot::Ready(Box::new(gui)),
                None => Boot::start(spec, config, plan, failed, &cc.egui_ctx),
            };
            Ok(Box::new(rmut_egui::Window::new(boot, saved)))
        }),
    )
    .map_err(|err| anyhow::anyhow!("{err}"))?;
    // The open failed inside the window: the error was shown there
    // and printed already; only the exit code is left to say.
    if failed_after.load(std::sync::atomic::Ordering::Relaxed) {
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse_args;

    fn parse(args: &[&str]) -> anyhow::Result<super::Cli> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn a_mailto_url_is_a_draft_not_a_mailbox() {
        let cli = parse(&["mailto:sam@example.com?subject=lunch"]).unwrap();
        assert!(cli.spec.is_none(), "the default mailbox opens");
        let mailto = cli.mailto.expect("the URL is kept as a draft");
        assert_eq!(mailto.subject, "lunch");
        // With a mailbox named too, that one opens under the draft.
        let cli = parse(&["-f", "~/Mail/work", "MAILTO:sam@example.com"]).unwrap();
        assert_eq!(cli.spec.as_deref(), Some("~/Mail/work"));
        assert!(cli.mailto.is_some());
        let cli = parse(&["~/Mail/work"]).unwrap();
        assert!(cli.mailto.is_none());
    }
}
