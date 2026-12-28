//! Calls: MeetCraft's meeting view as a page. The meeting code is MeetCraft's
//! (see ATTRIBUTION.md); this file only hosts it: network, sound, pictures and settings.
//!
//! Nothing runs until the page is opened for the first time. From then on a call goes on
//! while other pages are shown.

use std::path::PathBuf;
use std::time::Duration;

use meetcraft_engine::{NoticeKind, Session, Settings, Stage};
use meetcraft_media::{DeviceList, MediaLink};
use meetcraft_net::{random_u64, Host};
use meetcraft_ui_egui::{Clock, MeetUi, UiDevices, UiFrame};
use serde_json::{json, Value};

use crate::skins::Palette;
use crate::state::AppState;

#[derive(Default)]
pub struct Calls {
    live: Option<Box<Live>>,
}

struct Live {
    session: Session,
    host: Host,
    media: MediaLink,
    ui: MeetUi,
    saved: Option<Settings>,
}

impl Calls {
    /// In a call, being connected to one, or waiting to be let in.
    pub fn active(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| l.session.stage != Stage::Idle)
    }

    /// Called every frame, whichever page is shown, so that a call goes on.
    pub fn pump(&mut self, ctx: &egui::Context) {
        let Some(live) = &mut self.live else {
            return;
        };
        live.host.pump(&mut live.session);
        live.media.pump(&mut live.session);
        live.host.pump(&mut live.session);
        live.session.tick();
        let wait = if live.session.stage == Stage::Idle {
            500
        } else {
            33
        };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }

    fn open(&mut self, ctx: &egui::Context) -> &mut Live {
        self.live.get_or_insert_with(|| Box::new(Live::new(ctx)))
    }
}

impl Live {
    fn new(ctx: &egui::Context) -> Self {
        let mut session = Session::new(load_settings());
        if session.settings.personal_meeting.is_empty() {
            give_a_room(&mut session);
        }
        let mut ui = MeetUi::new();
        ui.embedded = true;
        ui.seed = random_u64();
        let mut media = sound();
        let wake = ctx.clone();
        media.on_picture(move || wake.request_repaint());
        Self {
            session,
            host: Host::new(),
            media,
            ui,
            saved: None,
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, dark: bool) {
        self.ui.dark = dark;
        self.ui.video = self
            .media
            .frames(&self.session)
            .into_iter()
            .map(|f| UiFrame {
                who: f.who,
                screen: f.screen,
                width: f.frame.width,
                height: f.frame.height,
                seq: f.frame.seq,
                data: f.frame.data,
            })
            .collect();
        self.ui.mic_level = self.media.mic_level();
        // Tests must not look at this computer's devices.
        if std::mem::take(&mut self.ui.want_devices) && !cfg!(test) {
            let d = DeviceList::look();
            self.ui.devices = UiDevices {
                microphones: d.microphones,
                speakers: d.speakers,
                cameras: d.cameras,
                windows: d.windows,
            };
        }
        let now = chrono::Local::now();
        self.ui.clock = Clock {
            now: u64::try_from(now.timestamp()).unwrap_or(0),
            offset: i64::from(now.offset().local_minus_utc()),
        };
        self.ui.show(ui, &mut self.session);
        // Requests to start other apps: none are offered on this page.
        self.ui.outward.clear();
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if self.saved.as_ref() == Some(&self.session.settings) {
            return;
        }
        if let Some(path) = settings_path() {
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| {
                    let text = serde_json::to_string_pretty(&json!(self.session.settings))?;
                    std::fs::write(&path, text)
                });
            if let Err(err) = written {
                self.session.notice(
                    NoticeKind::Error,
                    tlf!("The call settings were not saved: {err}", "err" => err),
                );
            }
        }
        self.saved = Some(self.session.settings.clone());
    }
}

#[cfg(not(test))]
fn sound() -> MediaLink {
    MediaLink::with_devices()
}

/// Tests must not use this computer's microphone and speakers.
#[cfg(test)]
fn sound() -> MediaLink {
    use meetcraft_media::{AudioIn, AudioOut};
    MediaLink::new(AudioIn::Tone(440.0), AudioOut::Null)
}

/// `calls.json` beside `ui.json`. Tests neither read nor write it.
fn settings_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    commscraft_core::config::app_data_dir().map(|base| base.join("calls.json"))
}

fn load_settings() -> Settings {
    let stored = settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    let mut settings = stored.map_or_else(Settings::default, |v| {
        // Through the command, so that what is on disk is checked like anything typed.
        let mut probe = Session::new(Settings::default());
        match probe.run("settings.set", &v) {
            Ok(_) => probe.settings,
            Err(_) => Settings::default(),
        }
    });
    if settings.name.is_empty() {
        settings.name = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .ok()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Guest".to_string());
    }
    settings
}

/// A room of one's own, made once: its number and passcode stay, so a link sent keeps working.
fn give_a_room(session: &mut Session) {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let number = 1_000_000_000 + random_u64() % 9_000_000_000;
    let passcode: String = (0..10)
        .filter_map(|_| {
            let at = usize::try_from(random_u64() % LETTERS.len() as u64).ok()?;
            LETTERS.get(at).map(|b| char::from(*b))
        })
        .collect();
    let room = json!({"personal_meeting": number.to_string(), "personal_passcode": passcode});
    if let Err(err) = session.run("settings.set", &room) {
        session.notice(NoticeKind::Error, err.to_string());
    }
}

pub fn show(ui: &mut egui::Ui, state: &mut AppState, pal: Palette) {
    let ctx = ui.ctx().clone();
    let dark = !state.skin.palette().is_light;
    let live = state.calls.open(&ctx);
    if live.session.stage == Stage::Idle {
        ui.label(
            egui::RichText::new(tla!("Calls need a meeting server that everyone in the call can reach. Its address is in Settings on this page. Calling by MeetCraft (yaya.tech)."))
            .size(12.0)
            .color(pal.muted),
        );
        ui.add_space(4.0);
    }
    live.show(ui, dark);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_runs_before_the_page_is_opened() {
        let ctx = egui::Context::default();
        let mut calls = Calls::default();
        calls.pump(&ctx);
        assert!(calls.live.is_none());
        assert!(!calls.active());
    }

    #[test]
    fn opening_gives_a_room_and_starts_no_call() {
        let ctx = egui::Context::default();
        let mut calls = Calls::default();
        let live = calls.open(&ctx);
        assert_eq!(live.session.settings.personal_meeting.len(), 10);
        assert_eq!(live.session.settings.personal_passcode.len(), 10);
        assert!(!calls.active());
    }

    #[test]
    fn the_page_puts_the_apps_colours_back() {
        let ctx = egui::Context::default();
        let mut st = crate::skins::SkinState::default();
        st.select(crate::skins::SkinId::DaylightStudio);
        st.apply_to_ctx(&ctx);
        let before = ctx.global_style().visuals.clone();
        let mut calls = Calls::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            calls.open(ui.ctx()).show(ui, true);
        });
        out.textures_delta.clear();
        assert!(ctx.global_style().visuals == before);
    }

    /// Two people meet over a real server in this process, sound included.
    #[test]
    fn two_people_meet_and_their_sound_connects() -> Result<(), String> {
        use std::sync::Arc;
        use std::time::Instant;
        let home = "127.0.0.1:0";
        let ip = [127, 0, 0, 1].into();
        let sfu = Arc::new(meetcraft_media::Sfu::start(home, ip)?);
        let server = meetcraft_net::serve(home, "test", Default::default(), sfu)?;
        let ctx = egui::Context::default();
        let mut people = [Calls::default(), Calls::default()];
        for (who, name) in people.iter_mut().zip(["Ada", "Bob"]) {
            let settings = &mut who.open(&ctx).session.settings;
            settings.name = name.to_string();
            settings.server = server.addr.to_string();
            settings.join_muted = false;
        }
        let until = |people: &mut [Calls; 2], what: &str, done: fn(&[Calls; 2]) -> bool| {
            let start = Instant::now();
            while !done(people) {
                if start.elapsed() > Duration::from_secs(15) {
                    return Err(format!("timed out waiting for: {what}"));
                }
                people.iter_mut().for_each(|p| p.pump(&ctx));
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        };
        let ada = &mut people[0].open(&ctx).session;
        ada.run("meeting.new", &json!({}))
            .map_err(|e| e.to_string())?;
        assert!(people[0].active());
        until(&mut people, "Ada in the meeting", |p| {
            p[0].live.as_ref().is_some_and(|l| l.session.in_meeting())
        })?;
        let ada = &mut people[0].open(&ctx).session;
        let info = ada
            .run("meeting.info", &json!({}))
            .map_err(|e| e.to_string())?;
        let link = json!({"link": info["link"]});
        let bob = &mut people[1].open(&ctx).session;
        bob.run("meeting.join", &link).map_err(|e| e.to_string())?;
        until(&mut people, "sound on both sides", |p| {
            p.iter()
                .all(|c| c.live.as_ref().is_some_and(|l| l.media.connected))
        })?;
        server.stop();
        Ok(())
    }
}
