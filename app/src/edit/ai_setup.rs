//! Explicit local configuration. No worker or config read until the user requests it.
use super::*;
use crate::ui::icons::*;
use egui::{RichText, Ui};
use super::dialogs::settings_field;
use outtake_mcp_setup as mcp;
use mcp::{Applied, Change, Client, Error, Health, HealthTest, Profile, Review, Spec};
use std::sync::mpsc::{Receiver, TryRecvError};

pub struct Setup {
    client: Client,
    profile: Profile,
    broker: Option<PathBuf>,
    root: Option<PathBuf>,
    suggestion: Option<PathBuf>,
    spec: Option<Spec>,
    snippet: String,
    command: String,
    review: Option<Review>,
    reviewing: Option<Receiver<mcp::Result<Review>>>,
    consent: bool,
    problem: Option<Error>,
    checking: Option<HealthTest>,
    health: Option<mcp::Result<Health>>,
    applied: Option<Applied>,
    applying: Option<Receiver<mcp::Result<Applied>>>,
    manual: bool,
    reveal_result: bool,
}
impl Setup {
    pub fn new(suggestion: Option<PathBuf>) -> Self {
        let client = Client::Codex;
        Self {
            client, profile: mcp::profile(client), broker: mcp::locate_broker(),
            root: None, suggestion, spec: None, snippet: String::new(), command: String::new(),
            review: None, reviewing: None, consent: false, problem: None, checking: None, health: None, applied: None, applying: None, manual: false, reveal_result: false,
        }
    }
    pub fn applying(&self) -> bool { self.applying.is_some() }
    pub fn select_root(&mut self, path: PathBuf) {
        if self.applying() { return; }
        self.root = Some(path);
        self.reset();
    }
    fn reset(&mut self) {
        self.review = None; self.reviewing = None; self.consent = false; self.problem = None; self.manual = self.client == Client::Generic; self.reveal_result = false;
        self.checking = None; self.health = None; self.applied = None;
        self.spec = None; self.snippet.clear(); self.command.clear();
        if let (Some(broker), Some(root)) = (&self.broker, &self.root) {
            match Spec::new(broker, root) {
                Ok(spec) => {
                    self.root = Some(spec.root().to_path_buf());
                    self.snippet = spec.config(self.client);
                    self.command = spec.command_line(self.client);
                    self.spec = Some(spec);
                }
                Err(e) => self.problem = Some(e),
            }
        }
    }
    fn poll(&mut self, ui: &mut Ui) {
        if let Some(test) = &self.checking {
            if let Some(result) = test.poll() { self.checking = None; self.health = Some(result); }
            else { ui.ctx().request_repaint_after(Duration::from_millis(200)); }
        }
        if let Some(rx) = &self.reviewing {
            match rx.try_recv() {
                Ok(Ok(review)) => { self.reviewing = None; self.review = Some(review); self.reveal_result = true; }
                Ok(Err(e)) => { self.reviewing = None; self.problem = Some(e); self.reveal_result = true; }
                Err(TryRecvError::Disconnected) => { self.reviewing = None; self.problem = Some(Error::new("Configuration review ended unexpectedly.")); }
                Err(TryRecvError::Empty) => ui.ctx().request_repaint_after(Duration::from_millis(200)),
            }
        }
        if let Some(rx) = &self.applying {
            match rx.try_recv() {
                Ok(Ok(applied)) => { self.applying = None; self.applied = Some(applied); self.reveal_result = true; }
                Ok(Err(e)) => { self.applying = None; self.problem = Some(e); self.reveal_result = true; }
                Err(TryRecvError::Disconnected) => { self.applying = None; self.problem = Some(Error::new("Configuration write ended unexpectedly.")); }
                Err(TryRecvError::Empty) => ui.ctx().request_repaint_after(Duration::from_millis(200)),
            }
        }
    }
    fn start_health(&mut self, ed: &Editor) {
        let Some(spec) = self.spec.clone() else { return };
        let wake = ed.st.wake.clone();
        self.health = None;
        match HealthTest::start(spec, move || wake()) {
            Ok(test) => self.checking = Some(test),
            Err(e) => self.health = Some(Err(e)),
        }
    }
    fn review(&mut self, ed: &Editor) {
        self.review = None; self.applied = None; self.consent = false; self.problem = None;
        let (Some(path), Some(spec)) = (self.profile.target.clone(), self.spec.clone()) else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let wake = ed.st.wake.clone();
        let client = self.client;
        match std::thread::Builder::new().name("outtake-mcp-review".into()).spawn(move || {
            let _ = tx.send(mcp::review(client, &path, &spec)); wake();
        }) {
            Ok(_) => self.reviewing = Some(rx),
            Err(e) => self.problem = Some(Error::detail("Could not start configuration review.", e)),
        }
    }
    fn apply(&mut self, ed: &Editor) {
        if !self.consent { return; }
        let Some(Review::Ready(plan)) = self.review.take() else { return };
        self.consent = false; self.problem = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let wake = ed.st.wake.clone();
        match std::thread::Builder::new().name("outtake-mcp-config".into()).spawn(move || {
            let _ = tx.send(plan.apply()); wake();
        }) {
            Ok(_) => self.applying = Some(rx),
            Err(e) => self.problem = Some(Error::detail("Could not start the configuration write.", e)),
        }
    }
}

fn color(ui: &mut Ui, text: impl Into<String>, c: egui::Color32) {
    ui.label(RichText::new(text.into()).font(font(12.0)).color(c));
}
fn path(ui: &mut Ui, p: &Path) {
    ui.label(RichText::new(p.to_string_lossy()).font(mono(11.5)).color(DIM));
}
fn error(ui: &mut Ui, e: &Error) {
    color(ui, tr(e.kind), WARN);
    if !e.detail.is_empty() { note(ui, &e.detail); }
}
fn copy(ui: &mut Ui, label: &str, text: &str, ed: &mut Editor) {
    if button(ui, Some(COPY), label, false).clicked() {
        ui.ctx().copy_text(text.to_owned()); ed.say(tr("Copied"), false);
    }
}
fn client_name(c: Client) -> &'static str {
    match c {
        Client::Codex => "Codex",
        Client::ClaudeDesktop => "Claude Desktop",
        Client::Cursor => "Cursor / Grok Build",
        Client::Copilot => "GitHub Copilot",
        Client::Generic => tr("Other MCP client"),
    }
}

pub fn show(ui: &mut Ui, ed: &mut Editor, s: &mut Setup, w: f32) {
    s.poll(ui);
    ui.add_enabled_ui(!s.applying(), |ui| {
        title(ui, tr("AI client"));
        let resp = settings_field(ui, LINK, client_name(s.client), DOWN, w);
        popup(&resp, w - 20.0, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for client in Client::ALL {
                if item_on(ui, None, client_name(client), "", s.client == client).clicked() {
                    if s.client != client {
                        s.client = client;
                        s.profile = mcp::profile(client);
                        s.reset();
                    }
                    ui.close();
                }
            }
        });
        if s.client == Client::Codex { note(ui, tr("Local Codex CLI or desktop app, not the ChatGPT website.")); }
        if !s.profile.detected && s.client.can_configure() { note(ui, tr("Client not found. You can still set it up.")); }
        ui.add_space(6.0);
        title(ui, tr("Project folder"));
        let folder = s.root.as_ref().map(|p| p.to_string_lossy()).unwrap_or_else(|| tr("Choose a folder").into());
        if settings_field(ui, FOLDER, &folder, RIGHT, w).on_hover_text(folder.to_string()).clicked() { ed.pick(Pick::AiRoot); }
        if let Some(p) = s.suggestion.clone().filter(|p| s.root.as_ref() != Some(p)) {
            if button(ui, None, tr("Use current project folder"), false).clicked() { s.select_root(p); }
        }
        note(ui, tr("The AI may read and edit files inside this folder."));
        ui.add_space(6.0);
        title(ui, tr("Connection"));
        if s.broker.is_none() {
            color(ui, tr("The Outtake MCP executable is missing."), WARN);
            note(ui, tr("Install the full Outtake package to use MCP."));
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled_ui(s.spec.is_some() && s.checking.is_none(), |ui| button(ui, Some(ACTIVITY), tr("Test connection"), false)).inner.clicked() { s.start_health(ed); }
                if s.checking.is_some() {
                    ui.spinner();
                    if button(ui, None, tr("Cancel"), false).clicked() { s.checking = None; }
                }
            });
            if let Some(Ok(h)) = &s.health {
                color(ui, format!("{} · {} {} · {} ms", tr("Server test passed"), h.tools, tr("tools"), h.elapsed_ms), GOOD);
                note(ui, &format!("Outtake v{} · {}", h.version, tr("Server stopped")));
                if !h.media_present { color(ui, tr("Native media worker missing; rendering is unavailable"), WARN); }
            } else if let Some(Err(e)) = &s.health { error(ui, e); }
        }
        ui.add_space(6.0);
        title(ui, tr("Configuration"));
        if s.profile.target.is_some() {
            if ui.add_enabled_ui(s.spec.is_some() && s.reviewing.is_none(), |ui| button(ui, Some(SETTINGS), tr("Review configuration"), false)).inner.clicked() { s.review(ed); }
            if s.reviewing.is_some() { ui.horizontal(|ui| { ui.spinner(); note(ui, tr("Reviewing configuration…")); }); }
        } else if s.client.can_configure() {
            note(ui, tr("Configuration location not found. Copy it manually."));
        }
        if let Some(Review::Already { .. }) = &s.review { color(ui, tr("Already configured for this folder"), GOOD); }
        let mut apply = false;
        if let Some(Review::Ready(plan)) = &s.review {
            rule(ui);
            title(ui, match plan.change { Change::Create => tr("Create a new configuration"), Change::Add => tr("Add the Outtake entry"), Change::Update => tr("Update the Outtake entry") });
            path(ui, &plan.path);
            if let Some(root) = &s.root { note(ui, tr("Project folder")); path(ui, root); }
            if let Some(old) = &plan.previous_root { note(ui, tr("Previous project folder")); path(ui, Path::new(old)); }
            note(ui, tr("Close the client first. Other settings stay intact; an existing file is backed up."));
            toggle(ui, &mut s.consent, tr("Allow writing this Outtake entry"));
            apply = ui.add_enabled_ui(s.consent, |ui| button(ui, None, tr("Apply configuration"), true)).inner.clicked();
        }
        if apply { s.apply(ed); }
        if let Some(a) = &s.applied {
            color(ui, tr("Configuration saved"), GOOD);
            path(ui, &a.path);
            if let Some(backup) = &a.backup { note(ui, tr("Backup")); path(ui, backup); }
            note(ui, tr("Restart your client and ask it to list Outtake tools."));
        }
        if let Some(e) = &s.problem { error(ui, e); }
        if s.reveal_result {
            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
            s.reveal_result = false;
        }
        if s.applied.is_none() && s.spec.is_some() { note(ui, tr("The client starts MCP when needed.")); }
        if s.spec.is_some() {
            if settings_field(ui, COPY, tr("Manual configuration"), if s.manual { UP } else { DOWN }, w).clicked() { s.manual = !s.manual; }
            if s.manual {
                if let Some(target) = &s.profile.target { path(ui, target); }
                if let Some(broker) = &s.broker { note(ui, tr("Server executable")); path(ui, broker); }
                if s.health.as_ref().is_some_and(|h| h.as_ref().is_ok_and(|h| h.media_present)) { note(ui, tr("Native media worker found")); }
                ui.label(RichText::new(&s.snippet).font(mono(11.5)).color(TEXT));
                ui.horizontal_wrapped(|ui| {
                    copy(ui, tr("Copy configuration"), &s.snippet, ed);
                    copy(ui, if s.client.setup_command().is_some() { tr("Copy setup command") } else { tr("Copy launch command") }, &s.command, ed);
                });
                note(ui, tr("Merge this entry; do not replace other settings. Restart your AI client afterwards."));
                note(ui, tr("Save projects before AI edits, then reopen the saved file to see changes."));
            }
        }
    });
    if s.applying() { ui.horizontal(|ui| { ui.spinner(); note(ui, tr("Writing configuration…")); }); }
}
