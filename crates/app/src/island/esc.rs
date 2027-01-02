//! Where Esc goes from a page that has nothing open inside it. Back follows the parents of panels.list; Esc does too,
//! but a page with its own icon in the section row is no step under More: Esc closes it.

use crate::panels::{self as table, PANELS};
use crate::{PanelWindow, Sections};
use slint::{ComponentHandle, Model};

/// The page has an icon in the section row (Sections.all, ui/shared/sections.slint).
pub(super) fn has_icon(ui: &PanelWindow, page: usize) -> bool {
    ui.global::<Sections>().get_all().iter().any(|s| s.page == PANELS[page].name)
}

/// The page that Esc goes to; None: the panel closes. A page that a ring set aside comes first.
pub(super) fn esc_up(page: Option<usize>, parked: Option<usize>, own_icon: bool) -> Option<usize> {
    parked.or_else(|| page.filter(|_| !own_icon).and_then(|p| PANELS[p].parent).and_then(table::index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules;
    use slint::PlatformError;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, WindowAdapter};
    use std::rc::Rc;

    const SECTIONS: [&str; 5] = ["spotify", "volume", "focus", "today", "shelf"];
    const UNDER_MORE: [&str; 7] = ["alarm", "kiln", "settings", "convert", "system", "meeting", "update"];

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

    fn at(name: &str) -> usize {
        table::index(name).unwrap()
    }

    /// Esc on this page, with the icons of the real section row.
    fn from(ui: &PanelWindow, name: &str, parked: Option<&str>) -> Option<&'static str> {
        esc_up(Some(at(name)), parked.map(at), has_icon(ui, at(name))).map(|p| PANELS[p].name)
    }

    #[test]
    fn a_page_with_its_own_icon_closes() {
        let ui = panel();
        for name in SECTIONS {
            assert_eq!(from(&ui, name, None), None, "{name}");
        }
        assert_eq!(from(&ui, "home", None), None, "More");
    }

    #[test]
    fn a_page_under_another_goes_up() {
        let ui = panel();
        for name in UNDER_MORE {
            assert_eq!(from(&ui, name, None), Some("home"), "{name}");
        }
        assert_eq!(from(&ui, "today-all", None), Some("today"));
    }

    #[test]
    fn a_page_set_aside_by_a_ring_comes_back() {
        let ui = panel();
        assert_eq!(from(&ui, "card-host", Some("today")), Some("today"));
        assert_eq!(from(&ui, "shelf", Some("today")), Some("today"));
    }

    // The island asks this before the place: in a field the first Esc only leaves it.
    #[test]
    fn a_field_on_a_section_page_is_left_first() {
        for name in SECTIONS {
            assert_eq!(rules::esc(true, PANELS[at(name)].parent.is_some()), rules::Esc::Blur, "{name}");
        }
    }
}
