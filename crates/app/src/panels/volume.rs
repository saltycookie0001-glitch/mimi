//! The Volume panel: the Windows volume, asked for when the panel shows and followed while it changes elsewhere.
//! Reading and setting it is the code of Settings (settings.rs); a test run does not touch the real volume.

use super::{Ctx, Def, settings};
use crate::{PanelWindow, VolumeData};
use serde_json::Value;
use slint::ComponentHandle;
use std::cell::Cell;

pub const DEF: Def = Def { wire, fill, event, closed, ..Def::NONE };

thread_local! {
    /// A level that came and is not in the panel yet, 0 to 100; under 0: no speaker.
    static LEVEL: Cell<Option<f32>> = const { Cell::new(None) };
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

fn wire(ui: &PanelWindow) {
    LEVEL.take();
    ASKED.set(false);
    ui.global::<VolumeData>().on_set_volume(|v| settings::volume(Some(v)));
}

fn fill(ui: &PanelWindow, _: &Ctx) {
    // Every panel is filled, open or not: the volume is asked for only while this one shows.
    let shows = crate::panels::index("volume").is_some_and(|i| i as i32 == ui.get_page());
    if shows && !ASKED.replace(true) {
        settings::volume(None);
    }
    show(&ui.global::<VolumeData>());
}

fn show(data: &VolumeData) {
    if let Some(v) = LEVEL.take() {
        data.set_level(v);
    }
}

fn event(name: &str, value: &Value) {
    let scale = match name {
        // The answer to a question or a change of this app: a percent.
        "set-volume" => 1.0,
        // A change from elsewhere: a part of 1.
        "volume" => 100.0,
        _ => return,
    };
    if let Some(v) = value.as_f64() {
        LEVEL.set(Some((v * scale) as f32));
    }
}

fn closed() {
    ASKED.set(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::PlatformError;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, WindowAdapter};
    use std::rc::Rc;

    /// Slint keeps its platform per thread, so each test has its own.
    struct Headless(Rc<MinimalSoftwareWindow>);

    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
    }

    fn panel() -> PanelWindow {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Headless(window))).unwrap();
        PanelWindow::new().unwrap()
    }

    #[test]
    fn the_level_reads_as_dashes_until_it_is_known() {
        let ui = panel();
        let data = ui.global::<VolumeData>();
        let text = [-1.0, 0.0, 100.0].map(|v| data.invoke_text(v).to_string());
        assert_eq!(text, ["--", "0", "100"]);
    }

    #[test]
    fn a_change_from_elsewhere_reaches_the_panel() {
        let ui = panel();
        let data = ui.global::<VolumeData>();
        event("set-volume", &42.0.into());
        show(&data);
        assert_eq!(data.get_level(), 42.0);
        event("volume", &0.25.into());
        show(&data);
        assert_eq!(data.get_level(), 25.0);
    }
}
