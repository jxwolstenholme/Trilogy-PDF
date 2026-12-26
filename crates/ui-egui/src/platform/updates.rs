//! Help ▸ Check for updates and the check at start, through `craft_update`: the flow itself is its
//! `Updater`; this module feeds it the app's unsaved-work facts and carries out what it asks for,
//! and shows the outcome of a check in `UpdateCheckDialog` on the app's `DialogHost`.

// PLAN: `craft::update` needs the `update` feature of the craft facade in crates/ui-egui/Cargo.toml (pdf-hub-w1, L-206).
#[cfg(not(target_arch = "wasm32"))]
use craft::ui::dialog::DialogResult;
#[cfg(not(target_arch = "wasm32"))]
use craft::update::stack_dialogs::{CheckChoice, UpdateCheckDialog};
#[cfg(not(target_arch = "wasm32"))]
use craft::update::updater::{Action, CheckContext, Status};
#[cfg(not(target_arch = "wasm32"))]
use craft::update::{CheckError, Os, PackageKind, Platform, Release};

use crate::PdfCraftApp;

/// Where every Trilogy PDF release is listed.
pub const RELEASES_PAGE: &str = "https://github.com/jxwolstenholme/Trilogy-PDF/releases";

/// The newest release of Trilogy PDF to offer, read from its own GitHub releases and nowhere else.
/// Blocking: it runs on the check's thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn newest_ready_release(check: &CheckContext) -> Result<Option<Release>, CheckError> {
    use craft::update::http::Fetched;
    let repo = check.app.repo;
    match check.http()?.get_api(&format!("https://api.github.com/repos/{repo}/releases?per_page=30"), None)? {
        Fetched::Body { text, .. } => release_to_offer(&text, repo, &check.version, Platform::current()),
        Fetched::NotModified => Ok(None),
        Fetched::NotFound => Err(format!("GitHub has no repository {repo}, or it is private").into()),
        Fetched::RateLimited { .. } => Err(CheckError::RateLimited),
    }
}

/// The release in GitHub's list `json` to offer a copy running `running` on `platform`. The
/// installers join a release about an hour and a half after it is published, so on Windows and
/// macOS one without its installer yet is an error that says so: the check at start stays quiet,
/// and a requested check shows the reason.
#[cfg(not(target_arch = "wasm32"))]
fn release_to_offer(json: &str, repo: &str, running: &str, platform: Option<Platform>) -> Result<Option<Release>, CheckError> {
    let running = craft::update::parse_version(running);
    let newer = craft::update::parse_github_release_list(json, repo, false)?
        .filter(|r| r.version.as_ref().zip(running.as_ref()).is_some_and(|(new, old)| craft::update::version::offers_update(new, old)));
    let Some(release) = newer else { return Ok(None) };
    let has_installers = platform.is_some_and(|p| matches!(p.os, Os::Windows | Os::MacOs));
    if has_installers && installer_url(&release, platform, false).is_none() {
        return Err(format!("Version {} is out, but its installer is not ready yet. Try again in an hour or two.", release.version_label()).into());
    }
    Ok(Some(release))
}

/// The download link of `release`'s installer for `platform`: the portable zip for a `portable`
/// copy, when the release has one.
#[cfg(not(target_arch = "wasm32"))]
fn installer_url(release: &Release, platform: Option<Platform>, portable: bool) -> Option<String> {
    let platform = platform?;
    let first: &[PackageKind] = if portable { &[PackageKind::PortableZip] } else { &[] };
    let kinds = [first, platform.default_kinds()].concat();
    craft::update::pick_asset(release, &[crate::UPDATE_APP.id], platform, &kinds).map(|(asset, _)| asset.url.clone())
}

/// Whether this copy runs from the unpacked Windows portable zip, which has `portable.txt` beside
/// the program.
#[cfg(not(target_arch = "wasm32"))]
fn is_portable() -> bool {
    cfg!(windows) && std::env::current_exe().is_ok_and(|exe| exe.with_file_name("portable.txt").is_file())
}

impl PdfCraftApp {
    /// Whether the app asks for a newer release on its first frame (off until the desktop app turns it on).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_startup_update_check(&mut self, on: bool) {
        self.startup_check = on;
    }

    /// Help ▸ Check for updates: ask for the latest release. The result dialog opens while the
    /// updater's status is not idle ([`Self::update_logic`]).
    pub fn check_for_updates(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.updater.check_now();
        #[cfg(target_arch = "wasm32")]
        self.open_url(RELEASES_PAGE);
    }

    /// One frame of the update flow, before the dialog host runs: starts the checks, drives the
    /// startup prompt, shows the result of a check and carries out what they ask for.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn update_logic(&mut self, ctx: &egui::Context) {
        self.updater.tick(ctx);
        // Settled on the first frame: a preference turned on later waits for the next start.
        let today = self.session.today();
        if std::mem::take(&mut self.startup_check) {
            self.update_check_day = Some(today);
            if self.update_check_at_start {
                self.first_update_check(today);
            }
        } else if self.update_check_day.is_some_and(|day| day != today) && matches!(self.updater.status(), Status::Idle) {
            // Left open past midnight: ask once more each day, as quietly as at start.
            self.update_check_day = Some(today);
            if self.update_check_at_start && !self.updater.prompt_open() {
                self.updater.check_now();
                self.updater.dismiss_status();
            }
        }
        // Answer any closed check-result dialog before `show_update_check`, so dismissing or
        // restarting does not immediately reopen the dialog while `status` is still non-idle.
        let dirty: Vec<usize> = (0..self.views.len()).filter(|&i| self.has_unsaved_work(i)).collect();
        self.answer_update_check(ctx, dirty.is_empty());
        self.show_update_check(ctx);

        // The restart helper is scheduled before the app closes, so no update starts over unsaved work.
        let can_save = dirty.iter().all(|&i| self.saves_in_place(i));
        match self.updater.run_with_save(&mut self.dialogs, dirty.is_empty(), can_save) {
            Action::OpenUrl(page) => self.download_update(&page),
            Action::Close => {
                self.request_quit(ctx);
            }
            // `None`, and any later action this app doesn't know: nothing to do this frame.
            _ => {}
        }
        if self.updater.take_save_request() {
            let mut saved = true;
            for &i in &dirty {
                saved &= self.save_view(ctx, i, crate::editing::SaveTarget::InPlace);
            }
            if !saved {
                // The save path has told the user why.
                self.updater.save_stopped(None);
            }
        }
    }

    /// The check at start; an offer already shown on this day is not repeated.
    #[cfg(not(target_arch = "wasm32"))]
    fn first_update_check(&mut self, today: (i64, u32, u32)) {
        if self.last_update_prompt_day == Some(today) {
            // A previous installation can still have finished or failed since the prompt appeared.
            self.updater.read_last_update();
        } else {
            self.updater.check_at_start();
        }
    }

    /// Download in the prompt: the installer for this computer, or the release's `page` when it
    /// has none.
    #[cfg(not(target_arch = "wasm32"))]
    fn download_update(&mut self, page: &str) {
        let installer = self.updater.available().and_then(|release| installer_url(release, Platform::current(), is_portable()));
        let Some(url) = installer else { return self.open_url(page) };
        self.open_url(&url);
        if cfg!(windows) && !is_portable() {
            self.notify_tr("The installer is downloading in your browser. Close Trilogy PDF, then open the installer to update.");
        }
    }

    /// Without an updater the web build has nothing to run.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn update_logic(&mut self, _ctx: &egui::Context) {}

    /// Whether tab `index` saves in place without a question: it has a path that is no mail
    /// temporary copy and none read back from a recovery sidecar.
    #[cfg(not(target_arch = "wasm32"))]
    fn saves_in_place(&self, index: usize) -> bool {
        let Some(view) = self.views.get(index) else { return false };
        let path = self.session.get(view.id).and_then(|d| d.path.as_deref());
        path.is_some_and(|p| !craft::dialogs::save::is_mail_temp_copy(std::path::Path::new(p))) && !self.recovered_paths.contains(&view.id)
    }

    /// Keeps the check-result dialog on the host while the updater has something to report, and
    /// feeds it.
    #[cfg(not(target_arch = "wasm32"))]
    fn show_update_check(&mut self, ctx: &egui::Context) {
        if matches!(self.updater.status(), Status::Idle) {
            if self.dialogs.is_open::<UpdateCheckDialog>() {
                self.dialogs.cancel::<UpdateCheckDialog>(ctx);
                let _ = self.dialogs.take::<UpdateCheckDialog>();
            }
            return;
        }
        if !self.dialogs.is_open::<UpdateCheckDialog>() {
            self.dialogs.open(UpdateCheckDialog::new(env!("CARGO_PKG_VERSION")));
        }
        let (status, installing, message) = (self.updater.status().clone(), self.updater.is_installing(), self.updater.status_message());
        if let Some(dialog) = self.dialogs.get_mut::<UpdateCheckDialog>() {
            dialog.set_status(status);
            dialog.set_installing(installing);
            dialog.set_message(message);
        }
    }

    /// Carries out the answer to the check-result dialog. With unsaved changes Restart to Update
    /// dismisses the result and asks about them through the quit path; Cancel there leaves the
    /// update ready.
    #[cfg(not(target_arch = "wasm32"))]
    fn answer_update_check(&mut self, ctx: &egui::Context, clean: bool) {
        let choice = match self.dialogs.take::<UpdateCheckDialog>() {
            Some(DialogResult::Ok(choice)) => choice,
            // The dialog host sends Cancel when it closes a dialog from outside (for example,
            // Escape). Consume it as Close so the last non-idle status doesn't reopen it.
            Some(DialogResult::Cancel) => CheckChoice::Close,
            _ => return,
        };
        match choice {
            CheckChoice::Close => self.updater.dismiss_status(),
            CheckChoice::CheckNow | CheckChoice::CheckAgain => self.updater.check_now(),
            CheckChoice::Update => {
                self.updater.request_install(clean);
            }
            CheckChoice::Download => self.open_url(RELEASES_PAGE),
            CheckChoice::RestartToUpdate if clean => self.updater.restart_to_update(),
            CheckChoice::RestartToUpdate => {
                self.updater.dismiss_status();
                self.request_quit(ctx);
            }
            _ => {}
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use craft::update::Arch;

    const REPO: &str = crate::UPDATE_APP.repo;
    const WINDOWS: Option<Platform> = Some(Platform { os: Os::Windows, arch: Arch::X64 });

    /// GitHub's list with one release `tag` that has `files`.
    fn list(tag: &str, files: &[&str]) -> String {
        let assets: Vec<_> = files
            .iter()
            .map(|name| serde_json::json!({"name": name, "size": 1, "browser_download_url": format!("https://github.com/{REPO}/releases/download/{tag}/{name}")}))
            .collect();
        serde_json::json!([{"tag_name": tag, "draft": false, "prerelease": false, "assets": assets}]).to_string()
    }

    /// The names `packaging/windows/package.ps1` gives the files, with the checksums the workflow adds.
    const FILES: [&str; 3] = ["trilogy-pdf-1.0.1-windows-x64-portable.zip", "trilogy-pdf-1.0.1-windows-x64.msi", "SHA256SUMS.txt"];

    #[test]
    fn a_release_is_offered_once_its_windows_installer_is_there() {
        let early = release_to_offer(&list("v1.0.1", &["SHA256SUMS.txt"]), REPO, "1.0.0", WINDOWS);
        assert!(matches!(&early, Err(CheckError::Failed(why)) if why.contains("1.0.1")), "{early:?}");

        let ready = release_to_offer(&list("v1.0.1", &FILES), REPO, "1.0.0", WINDOWS).unwrap().expect("offered");
        assert!(installer_url(&ready, WINDOWS, false).is_some_and(|url| url.ends_with("/v1.0.1/trilogy-pdf-1.0.1-windows-x64.msi")));
        assert!(installer_url(&ready, WINDOWS, true).is_some_and(|url| url.ends_with("-portable.zip")));
    }

    #[test]
    fn the_running_version_and_older_ones_are_not_offered() {
        for running in ["1.0.1", "1.1.0"] {
            assert!(release_to_offer(&list("v1.0.1", &FILES), REPO, running, WINDOWS).unwrap().is_none(), "{running}");
            assert!(release_to_offer(&list("v1.0.1", &[]), REPO, running, WINDOWS).unwrap().is_none(), "{running}: no installer to wait for");
        }
        assert!(release_to_offer("[]", REPO, "1.0.0", WINDOWS).unwrap().is_none(), "nothing published yet");
    }
}
