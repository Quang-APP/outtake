//! Explicit local configuration. No worker or config read until the user requests it.
use super::*;
use crate::ui::icons::*;
use egui::{RichText, Ui};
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
}
impl Setup {
    pub fn new(suggestion: Option<PathBuf>) -> Self {
        let client = Client::Codex;
        Self {
            client, profile: mcp::profile(client), broker: mcp::locate_broker(),
            root: None, suggestion, spec: None, snippet: String::new(), command: String::new(),
            review: None, reviewing: None, consent: false, problem: None, checking: None, health: None, applied: None, applying: None,
        }
    }
    pub fn applying(&self) -> bool { self.applying.is_some() }
    pub fn select_root(&mut self, path: PathBuf) {
        if self.applying() { return; }
        self.root = Some(path);
        self.reset();
    }
    fn reset(&mut self) {
        self.review = None; self.reviewing = None; self.consent = false; self.problem = None;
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
                Ok(Ok(review)) => { self.reviewing = None; self.review = Some(review); }
                Ok(Err(e)) => { self.reviewing = None; self.problem = Some(e); }
                Err(TryRecvError::Disconnected) => { self.reviewing = None; self.problem = Some(Error::new("Configuration review ended unexpectedly.")); }
                Err(TryRecvError::Empty) => ui.ctx().request_repaint_after(Duration::from_millis(200)),
            }
        }
        if let Some(rx) = &self.applying {
            match rx.try_recv() {
                Ok(Ok(applied)) => { self.applying = None; self.applied = Some(applied); }
                Ok(Err(e)) => { self.applying = None; self.problem = Some(e); }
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
    ui.label(RichText::new(p.to_string_lossy()).monospace().font(font(12.0)).color(TEXT));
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

pub fn show(ui: &mut Ui, ed: &mut Editor, s: &mut Setup, w: f32) {
    s.poll(ui);
    ui.label(RichText::new(tr("Connect to AI")).font(bold(20.0)));
    note(ui, tr("Connect a local AI client to your project folder. Outtake starts its MCP server only when needed."));
    ui.add_space(2.0);
    ui.add_enabled_ui(!s.applying(), |ui| {
        title(ui, tr("1. Choose your AI client"));
        let mut now = s.client;
        let a = pick(ui, &mut now, &[(Client::Codex, "Codex / ChatGPT local"), (Client::ClaudeDesktop, "Claude Desktop"), (Client::Cursor, "Cursor / Grok Build")], w);
        let b = pick(ui, &mut now, &[(Client::Copilot, "GitHub Copilot"), (Client::Generic, tr("Other MCP client"))], w);
        if a || b { s.client = now; s.profile = mcp::profile(now); s.reset(); }
        if s.client == Client::Generic {
            note(ui, tr("Use any local MCP client that supports stdio. Copy the configuration below."));
        } else if s.profile.detected {
            color(ui, tr("Client installation or configuration detected"), GOOD);
        } else {
            note(ui, tr("Client not detected. You can still prepare its configuration."));
        }
        if s.client == Client::Codex { note(ui, tr("For the local Codex CLI or desktop agent, not the ChatGPT website.")); }
        rule(ui);
        title(ui, tr("2. Choose a project folder"));
        note(ui, tr("The AI can read and edit projects, media and exports within this folder. Choose only files you want it to access."));
        if let Some(p) = &s.root { path(ui, p); }
        else { color(ui, tr("No project folder selected"), DIM); }
        ui.horizontal_wrapped(|ui| {
            if button(ui, Some(FOLDER), tr("Choose project folder"), false).clicked() { ed.pick(Pick::AiRoot); }
            if let Some(p) = s.suggestion.clone() {
                if button(ui, None, tr("Use current project folder"), false).clicked() { s.select_root(p); }
            }
        });
        rule(ui);
        title(ui, tr("3. Test connection"));
        if let Some(broker) = &s.broker {
            path(ui, broker);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled_ui(s.spec.is_some() && s.checking.is_none(), |ui| button(ui, Some(CHECK), tr("Test connection"), false)).inner.clicked() { s.start_health(ed); }
                if s.checking.is_some() {
                    ui.spinner();
                    if button(ui, None, tr("Cancel"), false).clicked() { s.checking = None; }
                }
            });
            if let Some(Ok(h)) = &s.health {
                color(ui, format!("{} · v{} · {} {} · {} ms", tr("Server verified"), h.version, h.tools, tr("tools"), h.elapsed_ms), GOOD);
                color(ui, if h.media_present { tr("Native media worker found") } else { tr("Native media worker missing; rendering is unavailable") }, if h.media_present { GOOD } else { WARN });
                note(ui, tr("The test process stopped. This verifies Outtake, not whether your AI client is connected."));
            } else if let Some(Err(e)) = &s.health { error(ui, e); }
        } else {
            color(ui, tr("The Outtake MCP executable is missing."), WARN);
            note(ui, tr("Install the full Outtake package with its MCP executable beside the app, then reopen this dialog."));
        }
        rule(ui);
        title(ui, tr("4. Configure your client"));
        if let Some(target) = &s.profile.target { path(ui, target); }
        else if s.client.can_configure() { color(ui, tr("The client configuration folder could not be located. Use the copied configuration manually."), WARN); }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(s.spec.is_some(), |ui| {
                copy(ui, tr("Copy configuration"), &s.snippet, ed);
                copy(ui, if s.client.setup_command().is_some() { tr("Copy setup command") } else { tr("Copy launch command") }, &s.command, ed);
            });
        });
        if s.spec.is_some() {
            note(ui, tr("Copy either the complete MCP entry or the command. Do not replace unrelated settings."));
            egui::CollapsingHeader::new(tr("Show configuration")).show(ui, |ui| {
                ui.label(RichText::new(&s.snippet).monospace().font(font(12.0)).color(TEXT));
            });
        }
        if s.profile.target.is_some() {
            if ui.add_enabled_ui(s.spec.is_some() && s.reviewing.is_none(), |ui| button(ui, None, tr("Review configuration"), false)).inner.clicked() { s.review(ed); }
            if s.reviewing.is_some() { ui.horizontal(|ui| { ui.spinner(); note(ui, tr("Reviewing configuration…")); }); }
        }
        if let Some(Review::Already { .. }) = &s.review { color(ui, tr("Outtake is already configured for this folder. Nothing needs to change."), GOOD); }
        let mut apply = false;
        if let Some(Review::Ready(plan)) = &s.review {
            title(ui, match plan.change { Change::Create => tr("Create a new configuration"), Change::Add => tr("Add the Outtake entry"), Change::Update => tr("Update the Outtake entry") });
            if let Some(old) = &plan.previous_root {
                note(ui, tr("Previous project folder")); path(ui, Path::new(old));
            }
            note(ui, tr("Close the AI client before applying. Other settings are preserved and an existing file is backed up."));
            ui.checkbox(&mut s.consent, tr("I agree to write this Outtake entry to the configuration shown above."));
            apply = ui.add_enabled_ui(s.consent, |ui| button(ui, Some(CHECK), tr("Apply configuration"), true)).inner.clicked();
        }
        if apply { s.apply(ed); }
        if let Some(a) = &s.applied {
            color(ui, tr("Configuration saved"), GOOD);
            path(ui, &a.path);
            if let Some(backup) = &a.backup { note(ui, tr("Backup")); path(ui, backup); }
        }
        if let Some(e) = &s.problem { error(ui, e); }
    });
    if s.applying() { ui.horizontal(|ui| { ui.spinner(); note(ui, tr("Writing configuration…")); }); }
    rule(ui);
    note(ui, tr("Restart or reload the AI client, then ask it to list Outtake tools. The client starts the server for its session; no service runs in the background."));
    note(ui, tr("Save your project before AI editing. Reopen the saved file to see changes; the server does not control the live editor."));
}
