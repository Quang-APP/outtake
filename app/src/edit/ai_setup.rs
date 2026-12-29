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
            review: None, reviewing: None, problem: None, checking: None, health: None, applied: None, applying: None, manual: false, reveal_result: false,
        }
    }
    pub fn applying(&self) -> bool { self.applying.is_some() }
    pub(super) fn confirming(&self) -> bool { matches!(&self.review, Some(Review::Ready(_))) }
    pub(super) fn configured(&self) -> bool { self.applied.is_some() || matches!(&self.review, Some(Review::Already { .. })) }
    pub(super) fn pending(&self) -> bool { self.reviewing.is_some() || self.applying() }
    pub(super) fn reveal_confirmation(&self) -> bool { self.confirming() && self.reveal_result }
    pub fn select_root(&mut self, path: PathBuf) {
        if self.applying() { return; }
        self.root = Some(path);
        self.reset();
    }
    fn reset(&mut self) {
        self.review = None; self.reviewing = None; self.problem = None; self.manual = self.profile.target.is_none(); self.reveal_result = false;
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
    pub(super) fn poll(&mut self, ctx: &egui::Context, ed: &Editor) {
        if let Some(test) = &self.checking {
            if let Some(result) = test.poll() { self.checking = None; self.health = Some(result); }
            else { ctx.request_repaint_after(Duration::from_millis(200)); }
        }
        if let Some(rx) = &self.reviewing {
            match rx.try_recv() {
                Ok(Ok(review)) => { self.reviewing = None; let already = matches!(&review, Review::Already { .. }); self.review = Some(review); self.reveal_result = true; if already { self.start_health(ed); } }
                Ok(Err(e)) => { self.reviewing = None; self.problem = Some(e); self.reveal_result = true; }
                Err(TryRecvError::Disconnected) => { self.reviewing = None; self.problem = Some(Error::new("Configuration review ended unexpectedly.")); }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
            }
        }
        if let Some(rx) = &self.applying {
            match rx.try_recv() {
                Ok(Ok(applied)) => { self.applying = None; self.applied = Some(applied); self.reveal_result = true; self.start_health(ed); }
                Ok(Err(e)) => { self.applying = None; self.problem = Some(e); self.reveal_result = true; }
                Err(TryRecvError::Disconnected) => { self.applying = None; self.problem = Some(Error::new("Configuration write ended unexpectedly.")); }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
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
        self.review = None; self.applied = None; self.problem = None; self.checking = None; self.health = None;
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
    // Called only by the explicit Allow and connect footer action, after review.
    fn apply(&mut self, ed: &Editor) {
        let Some(Review::Ready(plan)) = self.review.take() else { return };
        self.problem = None;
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
    ui.add(egui::Label::new(RichText::new(p.to_string_lossy()).font(mono(11.5)).color(DIM)).wrap().selectable(true));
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

fn health_status(ui: &mut Ui, ed: &Editor, s: &mut Setup) {
    if s.checking.is_some() {
        ui.horizontal(|ui| { ui.spinner(); note(ui, tr("Testing connection…")); });
    }
    if let Some(Ok(h)) = &s.health {
        color(ui, format!("{} · {} {} · {} ms", tr("Server test passed"), h.tools, tr("tools"), h.elapsed_ms), GOOD);
        note(ui, &format!("Outtake v{} · {}", h.version, tr("Server stopped")));
        if !h.media_present { color(ui, tr("Native media worker missing; rendering is unavailable"), WARN); }
    } else if let Some(Err(e)) = &s.health {
        error(ui, e);
        if button(ui, Some(ACTIVITY), tr("Test connection"), false).clicked() { s.start_health(ed); }
    }
}
pub fn show(ui: &mut Ui, ed: &mut Editor, s: &mut Setup, w: f32) {
    if let Some(Review::Ready(plan)) = &s.review {
        // A dedicated confirmation page within the same stable shell. No write
        // has happened, and the footer provides one explicit consent action.
        title(ui, tr("Confirm AI connection"));
        note(ui, client_name(s.client));
        ui.add_space(6.0);
        title(ui, tr("Configuration"));
        note(ui, match plan.change { Change::Create => tr("Create a new configuration"), Change::Add => tr("Add the Outtake entry"), Change::Update => tr("Update the Outtake entry") });
        path(ui, &plan.path);
        ui.add_space(6.0);
        title(ui, tr("Project folder"));
        if let Some(root) = &s.root { path(ui, root); }
        note(ui, tr("The AI may read and edit files inside this folder."));
        if let Some(old) = &plan.previous_root { note(ui, tr("Previous project folder")); path(ui, Path::new(old)); }
        note(ui, tr("Close the client first. Other settings stay intact; an existing file is backed up."));
        s.reveal_result = false;
        return;
    }

    if s.pending() {
        // Progress is a page replacement, not an expanding form.
        ui.horizontal(|ui| {
            ui.spinner();
            title(ui, if s.applying() { tr("Writing configuration…") } else { tr("Reviewing configuration…") });
        });
        if let Some(target) = &s.profile.target { path(ui, target); }
        if let Some(root) = &s.root { note(ui, tr("Project folder")); path(ui, root); }
        return;
    }
    if s.configured() {
        title(ui, tr("Configuration saved"));
        color(ui, tr("Configured — restart AI client if open."), GOOD);
        note(ui, client_name(s.client));
        if let Some(Review::Already { path: target }) = &s.review {
            note(ui, tr("Already configured for this folder"));
            path(ui, target);
        }
        if let Some(a) = &s.applied {
            path(ui, &a.path);
            if let Some(backup) = &a.backup { note(ui, tr("Backup")); path(ui, backup); }
        }
        if let Some(root) = &s.root { note(ui, tr("Project folder")); path(ui, root); }
        ui.add_space(6.0);
        health_status(ui, ed, s);
        note(ui, tr("The client starts MCP when needed."));
        s.reveal_result = false;
        return;
    }
    ui.add_enabled_ui(!s.applying(), |ui| {
        title(ui, tr("AI client"));
        let resp = settings_field(ui, LINK, client_name(s.client), DOWN, w);
        if let Some(client) = choice_popup(&resp, s.client, &Client::ALL.map(|c| (c, client_name(c)))) {
            if s.client != client {
                s.client = client;
                s.profile = mcp::profile(client);
                s.reset();
            }
        }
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
        if s.root.is_none() { note(ui, tr("Choose a project folder to enable connection.")); }
        ui.add_space(6.0);
        if s.broker.is_none() {
            color(ui, tr("The Outtake MCP executable is missing."), WARN);
            note(ui, tr("Install the full Outtake package to use MCP."));
        }
        health_status(ui, ed, s);
        if let Some(e) = &s.problem { error(ui, e); }
        s.reveal_result = false;
        if s.profile.target.is_none() && s.client.can_configure() { note(ui, tr("Configuration location not found. Copy it manually.")); }
        if s.applied.is_none() && s.spec.is_some() { note(ui, tr("The client starts MCP when needed.")); }
        if s.spec.is_some() {
            if settings_field(ui, COPY, tr("Manual configuration"), if s.manual { UP } else { DOWN }, w).clicked() { s.manual = !s.manual; }
            if s.manual {
                if ui.add_enabled_ui(s.checking.is_none(), |ui| button(ui, Some(ACTIVITY), tr("Test connection"), false)).inner.clicked() { s.start_health(ed); }
                if s.checking.is_some() && button(ui, None, tr("Cancel"), false).clicked() { s.checking = None; }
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
}

/// The primary action is always visible in the stationary modal footer.
/// A successful write and an already-matching config only start a short local
/// handshake. Neither silently starts nor claims to connect the AI client.
pub fn footer(ui: &mut Ui, ed: &mut Editor, s: &mut Setup) -> bool {
    // Keep the primary action and secondary action in the same slots even
    // when the page replaces its contents with review or progress.
    const PRIMARY: Option<f32> = Some(174.0);
    const SECONDARY: Option<f32> = Some(106.0);
    if s.confirming() {
        if button_w(ui, None, tr("Allow and connect"), true, PRIMARY).clicked() { s.apply(ed); }
        else if button_w(ui, None, tr("Cancel"), false, SECONDARY).clicked() {
            s.review = None;
            s.reveal_result = false;
        }
        return false;
    }
    let configured = s.configured();
    let automatic = s.profile.target.is_some();
    let busy = s.applying() || s.reviewing.is_some();
    let done = if automatic && !configured {
        if ui.add_enabled_ui(!busy && s.spec.is_some(), |ui| button_w(ui, Some(LINK), tr("Connect to AI"), true, PRIMARY)).inner.clicked() {
            s.review(ed);
        }
        ui.add_enabled_ui(!s.applying(), |ui| button_w(ui, None, tr("Done"), false, SECONDARY)).inner.clicked()
    } else {
        ui.add_enabled_ui(!s.applying(), |ui| button_w(ui, None, tr("Done"), true, PRIMARY)).inner.clicked()
    };
    if ui.add_enabled_ui(!s.applying(), |ui| button_w(ui, Some(LEFT), tr("Settings"), false, SECONDARY)).inner.clicked() {
        ed.dialog = Some(Dialog::Settings);
    }
    if configured && button_w(ui, None, tr("Change"), false, SECONDARY).clicked() { s.reset(); }
    done
}
