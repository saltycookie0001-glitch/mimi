//! Where an update stands, and what the panel shows for it. Pure: no window, no network, no thread.
//!
//! One tap on Install runs: download and check -> nothing in the way? -> save everything -> still nothing in the way?
//! -> start the installer -> quit. When something is in the way (a ring, a focus round, typed text), the checked file
//! waits and the owner taps again.

/// Why a check, a download or a start failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Network,
    Unavailable,
    Signature,
    Installer,
    /// The browser did not open.
    Open,
    /// Something of the owner's did not reach the disk.
    Save,
    /// The check did not reach the server.
    Offline,
    /// The release was pulled: nothing newer is there to download.
    Gone,
    Other,
}

impl Fault {
    /// From `mimi_shell::update::Error::kind`.
    pub fn of(kind: &str) -> Self {
        match kind {
            "network" => Self::Network,
            "unavailable" => Self::Unavailable,
            "signature" => Self::Signature,
            "installer" => Self::Installer,
            "none" => Self::Gone,
            _ => Self::Other,
        }
    }
}

/// What a restart now would lose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Block {
    Ring,
    Focus,
    Typed,
    Convert,
    Phone,
    Unsaved,
}

/// What is going on in the app, as far as a restart is concerned.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Busy {
    pub ring: bool,
    pub focus: bool,
    pub typed: bool,
    pub convert: bool,
    pub phone: bool,
    pub unsaved: bool,
}

impl Busy {
    /// The most urgent one.
    pub fn block(self) -> Option<Block> {
        [(self.ring, Block::Ring), (self.typed, Block::Typed), (self.unsaved, Block::Unsaved), (self.focus, Block::Focus), (self.convert, Block::Convert), (self.phone, Block::Phone)]
            .into_iter()
            .find_map(|(on, block)| on.then_some(block))
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    /// Nothing runs; an offer may wait.
    #[default]
    Idle,
    Checking,
    /// The check found nothing newer.
    Latest,
    /// The check failed.
    NoAnswer(Fault),
    /// 0 to 100, -1: the size is unknown.
    Downloading(i64),
    /// Everything is written to disk before the installer closes Mimi.
    Saving,
    /// The installer starts; Mimi quits.
    Installing,
    /// The checked file waits for the owner's tap. Some: what is still in the way.
    Waiting(Option<Block>),
    Failed(Fault),
    /// The first start after an update.
    Done,
}

/// What the app has to do next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Check,
    Download,
    /// Look whether something is in the way.
    Guard,
    /// Write everything to disk.
    Save,
    Launch,
    Quit,
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct State {
    /// The newer version that was found.
    pub offer: Option<String>,
    pub stage: Stage,
    /// A checked installer is on disk.
    pub ready: bool,
}

impl State {
    /// A download, a save or an installer runs: a second tap and a check do nothing.
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Downloading(_) | Stage::Saving | Stage::Installing)
    }

    /// Another version is offered now, or none: the saved file is not the update any more, so its name must not be on
    /// the panel that starts it. The next download, or the exit, removes it.
    fn replaced(&mut self, version: &Option<String>) {
        if self.ready && *version != self.offer {
            self.ready = false;
            if matches!(self.stage, Stage::Waiting(_)) {
                self.stage = Stage::Idle;
            }
        }
    }

    /// The background check told something (mimi-1.2: "update-ready" and "update-none").
    pub fn found(&mut self, version: Option<String>) {
        if self.busy() {
            return;
        }
        self.replaced(&version);
        match &version {
            Some(v) if Some(v) != self.offer.as_ref() && !matches!(self.stage, Stage::Waiting(_)) => self.stage = Stage::Idle,
            None if !matches!(self.stage, Stage::Waiting(_)) => self.stage = Stage::Idle,
            _ => {}
        }
        self.offer = version;
    }

    /// The owner asks for a check.
    pub fn check(&mut self) -> Option<Step> {
        if self.busy() || matches!(self.stage, Stage::Checking | Stage::Waiting(_)) {
            return None;
        }
        self.stage = Stage::Checking;
        Some(Step::Check)
    }

    pub fn checked(&mut self, result: Result<Option<String>, Fault>) {
        if self.stage != Stage::Checking {
            return;
        }
        self.stage = match result {
            Ok(found) => {
                let none = found.is_none();
                self.replaced(&found);
                self.offer = found;
                if none { Stage::Latest } else { Stage::Idle }
            }
            // Nothing was downloading: the words of a stopped download would be wrong.
            Err(Fault::Network) => Stage::NoAnswer(Fault::Offline),
            Err(fault) => Stage::NoAnswer(fault),
        };
    }

    /// Install, Try again or Restart: only the owner's tap comes here.
    pub fn tap(&mut self) -> Option<Step> {
        match self.stage {
            Stage::Downloading(_) | Stage::Saving | Stage::Installing | Stage::Checking | Stage::Done => None,
            Stage::NoAnswer(_) => self.check(),
            _ if self.ready => Some(Step::Guard),
            _ if self.offer.is_none() => self.check(),
            _ => {
                self.stage = Stage::Downloading(0);
                Some(Step::Download)
            }
        }
    }

    pub fn percent(&mut self, pct: i64) {
        if matches!(self.stage, Stage::Downloading(_)) {
            self.stage = Stage::Downloading(pct.clamp(-1, 100));
        }
    }

    pub fn downloaded(&mut self, result: Result<(), Fault>) -> Option<Step> {
        if !matches!(self.stage, Stage::Downloading(_)) {
            return None;
        }
        match result {
            Ok(()) => {
                self.ready = true;
                self.stage = Stage::Downloading(100);
                Some(Step::Guard)
            }
            Err(Fault::Gone) => {
                (self.offer, self.stage) = (None, Stage::Latest);
                None
            }
            Err(fault) => {
                self.stage = Stage::Failed(fault);
                None
            }
        }
    }

    /// Before the saves. `busy`: what is going on now.
    pub fn guard(&mut self, busy: Busy) -> Option<Step> {
        if !self.ready {
            return None;
        }
        if let Some(block) = busy.block() {
            self.stage = Stage::Waiting(Some(block));
            return None;
        }
        self.stage = Stage::Saving;
        Some(Step::Save)
    }

    /// The saves are over: `ok` when all of it is on disk. Something may have started meanwhile.
    pub fn saved(&mut self, ok: bool, busy: Busy) -> Option<Step> {
        if self.stage != Stage::Saving {
            return None;
        }
        if !ok {
            self.stage = Stage::Failed(Fault::Save);
            return None;
        }
        if let Some(block) = busy.block() {
            self.stage = Stage::Waiting(Some(block));
            return None;
        }
        self.stage = Stage::Installing;
        Some(Step::Launch)
    }

    pub fn launched(&mut self, result: Result<(), Fault>) -> Option<Step> {
        if self.stage != Stage::Installing {
            return None;
        }
        // The updater takes the file either way.
        self.ready = false;
        match result {
            Ok(()) => Some(Step::Quit),
            Err(fault) => {
                self.stage = Stage::Failed(fault);
                None
            }
        }
    }

    /// Something changed in the app while the file waits. True: it is free now, and was not before.
    pub fn look(&mut self, busy: Busy) -> bool {
        let Stage::Waiting(before) = self.stage else { return false };
        let now = busy.block();
        self.stage = Stage::Waiting(now);
        before.is_some() && now.is_none()
    }

    /// The browser did not open (the "Download" key).
    pub fn not_opened(&mut self) {
        if !self.busy() {
            self.stage = Stage::Failed(Fault::Open);
        }
    }

    /// Mimi was updated: the panel says so once. false: something else is on it.
    pub fn news(&mut self) -> bool {
        let quiet = self.stage == Stage::Idle;
        if quiet {
            self.stage = Stage::Done;
        }
        quiet
    }

    /// The panel was left: what was only a report is over.
    pub fn seen(&mut self) {
        if matches!(self.stage, Stage::Latest | Stage::Done) {
            self.stage = Stage::Idle;
        }
    }

    /// The mark on the gear of Home: 0 none, 1 an update waits, 2 one runs, 3 it failed.
    pub fn mark(&self) -> i32 {
        match self.stage {
            Stage::Downloading(_) | Stage::Saving | Stage::Installing => 2,
            Stage::Failed(_) => 3,
            Stage::Waiting(_) => 1,
            _ => i32::from(self.offer.is_some()),
        }
    }
}

/// The sign inside the bowl.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Percent(i64),
    Arrow,
    Box,
    Check,
    Bang,
    Dots,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Install,
    Check,
    Restart,
    Later,
    Retry,
    Download,
    Ok,
}

/// What the panel shows. The words come from update.rs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct View {
    /// How full the bowl is, 0 to 100.
    pub level: i64,
    pub red: bool,
    pub sign: Sign,
    /// The main key first.
    pub keys: &'static [Key],
}

impl View {
    pub fn of(state: &State) -> Self {
        // A sign over a low pool stays one colour; the glaze that rises is the download itself.
        let v = |level, sign, keys| View { level, red: false, sign, keys };
        let failed = |keys| View { level: 68, red: true, sign: Sign::Bang, keys };
        match &state.stage {
            Stage::Idle if state.offer.is_some() => v(18, Sign::Arrow, &[Key::Install]),
            Stage::Idle => v(18, Sign::Arrow, &[Key::Check]),
            Stage::Checking => v(18, Sign::Dots, &[]),
            Stage::Latest => v(100, Sign::Check, &[Key::Ok]),
            Stage::NoAnswer(_) => failed(&[Key::Retry, Key::Download]),
            Stage::Downloading(p) if *p < 0 => v(18, Sign::Arrow, &[]),
            // A file that is complete shows as full while it is checked.
            Stage::Downloading(p) => v(*p, Sign::Percent(*p), &[]),
            Stage::Saving | Stage::Installing => v(100, Sign::Box, &[]),
            Stage::Waiting(_) => v(100, Sign::Box, &[Key::Restart, Key::Later]),
            Stage::Failed(_) => failed(&[Key::Retry, Key::Download]),
            Stage::Done => v(100, Sign::Check, &[Key::Ok]),
        }
    }
}

#[cfg(test)]
#[path = "update_state_tests.rs"]
mod tests;
