// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah

//! CI's export run: a project made of one clip and exported, by the same
//! messages the launch screen, the media bin and the Export sheet send, in
//! the window's event loop and from inside its events, the way a person's
//! taps start them. A launch-only smoke run never reached an export, and
//! 0.2.10 and 0.2.11 shipped with every export on every phone freezing the
//! window the moment it started (#747, #786).
//!
//! Each step waits for the one before to have landed - the project open,
//! the clip probed into the bin, the clip on the timeline - and the run
//! ends when the export does: status 0 with "smoke: export finished" in the
//! log, 1 with the reason. A step that does not land within
//! [`STEP_LIMIT`] ends it as well, with the step named; a window that has
//! stopped answering is what the caller's own clock and the system's
//! not-responding report are for, since a stuck event loop runs no timer.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::doc_view;
use crate::host::Shell;
use crate::panes::Msg;
use crate::panes::export::ExportMsg;
use crate::panes::media_bin::MediaMsg;
use crate::panes::start::StartMsg;
use crate::ui::ExportPhase;

/// How long one step may take before the run fails on it. An export of a
/// short clip on an emulator in software is well under a minute.
const STEP_LIMIT: Duration = Duration::from_secs(240);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// The clip dropped on the launch screen, and its project made.
    Make,
    /// The project is open: waiting for the clip to be probed into the bin.
    Place,
    /// The clip is on its way to the timeline: Export once it is there.
    Export,
    /// The export is running.
    Watch,
}

impl Step {
    fn waiting_for(self) -> &'static str {
        match self {
            Step::Make => "the project to open",
            Step::Place => "the clip to reach the bin",
            Step::Export => "the clip to reach the timeline",
            Step::Watch => "the export to end",
        }
    }
}

/// Starts the run's steps on a timer of the window's event loop; the timer
/// is held for as long as the loop runs.
pub(crate) fn drive(clip: PathBuf) -> slint::Timer {
    log::info!("smoke: exporting {}", clip.display());
    let step = Cell::new(Step::Make);
    let since = Cell::new(Instant::now());
    let began = RefCell::new(None::<Instant>);
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(250),
        move || {
            Shell::with(|shell, app| {
                // Something else of the window's has the studio this tick.
                let Ok(mut studio) = shell.studio.try_borrow_mut() else {
                    return;
                };
                let now = step.get();
                let next = match now {
                    Step::Make => {
                        studio.handle(Msg::Start(StartMsg::Dropped(vec![clip.clone()])));
                        studio.handle(Msg::Start(StartMsg::Create));
                        if studio.session.is_some() {
                            Some(Step::Place)
                        } else if !studio.start.error.is_empty() {
                            fail(&format!("making the project failed: {}", studio.start.error));
                        } else {
                            fail("the project was neither made nor refused");
                        }
                    }
                    Step::Place => {
                        let first = doc_view::bin(studio.doc()).next().map(|(id, _)| id.to_string());
                        first.map(|id| {
                            studio.media.selected.clear();
                            studio.media.selected.insert(id);
                            studio.handle(Msg::Media(MediaMsg::AddSelectedAtPlayhead));
                            Step::Export
                        })
                    }
                    Step::Export if std::env::var_os("CONFASTCAT_SMOKE_SHORTCUTS").is_some()
                        && !doc_view::items(studio.doc()).is_empty() => {
                        drop(studio);
                        smoke_shortcuts(shell, &app);
                        return;
                    }
                    Step::Export => (!doc_view::items(studio.doc()).is_empty()).then(|| {
                        studio.handle(Msg::Export(ExportMsg::Open));
                        studio.handle(Msg::Export(ExportMsg::Start));
                        // Left from a run before on the same device.
                        if matches!(
                            studio.confirm,
                            Some(crate::studio::Confirm::ReplaceExport { .. })
                        ) {
                            studio.confirm = None;
                            studio.handle(Msg::Export(ExportMsg::Overwrite));
                        }
                        log::info!("smoke: export started");
                        *began.borrow_mut() = Some(Instant::now());
                        Step::Watch
                    }),
                    Step::Watch => match studio.export.phase {
                        ExportPhase::Done => {
                            let written = studio.export.written.clone();
                            let bytes = std::fs::metadata(&written).map(|meta| meta.len()).ok();
                            let secs = began.borrow().map_or(0.0, |at| at.elapsed().as_secs_f32());
                            match bytes {
                                Some(bytes) if bytes > 0 => {
                                    log::info!(
                                        "smoke: export finished in {secs:.1} s · {written} · {bytes} bytes"
                                    );
                                    crate::leave(0);
                                }
                                _ if written.is_empty() => {
                                    log::info!("smoke: export finished in {secs:.1} s · {written}");
                                    crate::leave(0);
                                }
                                _ => fail(&format!(
                                    "the export said it was done, and {written} is missing or empty"
                                )),
                            }
                        }
                        ExportPhase::Failed => {
                            fail(&format!("the export failed: {}", studio.export.message))
                        }
                        ExportPhase::Idle | ExportPhase::Running => None,
                    },
                };
                match next {
                    Some(next) => {
                        step.set(next);
                        since.set(Instant::now());
                    }
                    None if since.get().elapsed() > STEP_LIMIT => fail(&format!(
                        "waited {} s for {}",
                        STEP_LIMIT.as_secs(),
                        now.waiting_for()
                    )),
                    None => {}
                }
                drop(studio);
                shell.studio.borrow().publish(&app, &shell.models);
            });
        },
    );
    timer
}

/// Exercise the compiled app's real Slint event route, with synthetic
/// logical keys. Native Windows hardware keyboard input is a separate check.
fn smoke_shortcuts(shell: &Shell, app: &crate::ui::App) {
    use slint::{ComponentHandle, platform::WindowEvent};
    let press = |key: &str| {
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    };
    let (id, original) = {
        let mut state = shell.studio.borrow_mut();
        let Some((id, clip)) = doc_view::items(state.doc()).into_iter().next() else {
            fail("keyboard fixture missing");
        };
        let len = doc_view::len_secs(clip.len);
        state.selection.clear();
        for binding in ["delete-left", "delete-right", "play"] {
            state.prefs.keybinds.remove(binding);
        }
        (id, len)
    };
    if original <= 0.3 {
        fail("keyboard fixture is too short");
    }
    let read = || {
        let state = shell.studio.borrow();
        let clip = doc_view::item(state.doc(), id).expect("fixture clip");
        (clip.start, clip.offset, clip.len, state.playing)
    };
    let editor = app.global::<crate::ui::Editor>();
    app.invoke_blur();
    editor.invoke_seek((original / 3.0) as f32);
    press(" ");
    let before = read();
    if !before.3 {
        fail("Space did not start playback");
    }
    press("й");
    let left = read();
    if left.1 <= before.1 || left.2 >= before.2 || !left.3 {
        fail("Й did not trim the picture while playback continued");
    }
    press(" ");
    let paused = read();
    if paused.3 {
        fail("Space did not pause");
    }
    editor.invoke_seek((doc_view::secs(left.0) + doc_view::len_secs(left.2) / 2.0) as f32);
    app.window()
        .dispatch_event(WindowEvent::KeyPressRepeated { text: "w".into() });
    app.window()
        .dispatch_event(WindowEvent::KeyReleased { text: "w".into() });
    if read() != paused {
        fail("holding W trimmed the timeline");
    }
    shell
        .studio
        .borrow_mut()
        .prefs
        .keybinds
        .insert("delete-right".into(), "x".into());
    press("ц");
    press("w");
    if read() != paused {
        fail("the old W ignored the custom binding");
    }
    press("x");
    let right = read();
    if right.2 >= left.2 || right.1 != left.1 {
        fail("custom shortcut did not trim from the right");
    }
    shell
        .studio
        .borrow_mut()
        .prefs
        .keybinds
        .remove("delete-right");
    editor.invoke_seek((doc_view::secs(right.0) + doc_view::len_secs(right.2) / 2.0) as f32);
    app.invoke_app_menu_selected("settings".into());
    press("w");
    if read() != right {
        fail("W edited the timeline while Settings was open");
    }
    app.invoke_settings_closed();
    press("w");
    if read().2 >= right.2 {
        fail("W did not work directly after Settings closed");
    }
    log::info!("smoke: keyboard shortcuts and playhead trim passed through the window");
    crate::leave(0);
}

/// Ends the run as failed, with the reason in the log.
fn fail(why: &str) -> ! {
    log::error!("smoke: the export run failed: {why}");
    crate::leave(1)
}
