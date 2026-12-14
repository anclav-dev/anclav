//! The fonts of a Windows or macOS persona (ADR 0013): taken once, on the
//! person's request, from their own (this computer's when it is a Mac, a
//! folder of their Windows fonts) into a read-only disk every profile of that
//! system shares; and what of the system's set they hold. Nothing is shipped
//! or fetched.

use std::path::PathBuf;

use anclav_domain::{FontStatus, FontSystem, shown_on};

use crate::error::{AppError, StepExt};
use crate::ports::MachineDisks;

#[derive(Debug)]
pub struct FontsService<'a, D> {
    disks: &'a D,
}

impl<'a, D: MachineDisks> FontsService<'a, D> {
    pub fn new(disks: &'a D) -> Self {
        Self { disks }
    }

    /// What the fonts taken for `system` hold of it (nothing, before they are).
    pub fn status(&self, system: FontSystem) -> Result<FontStatus, AppError> {
        let disk = self.disks.fonts(system).step("read the fonts")?;
        let families = disk.as_ref().map_or(&[][..], |d| d.families.as_slice());
        Ok(FontStatus::of(system, disk.is_some(), families))
    }

    /// Takes the font files in `from` that hold a family a browser on `system`
    /// shows, in place of the ones taken before. `None`: no file there does,
    /// and nothing changed.
    pub fn take(&self, system: FontSystem, from: &[PathBuf]) -> Result<Option<FontStatus>, AppError> {
        let keep = |family: &str| shown_on(system, family);
        Ok(self
            .disks
            .take_fonts(system, from, &keep)
            .step("take the fonts")?
            .map(|disk| FontStatus::of(system, true, &disk.families)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeDisks;

    #[test]
    fn fonts_are_taken_only_for_what_the_system_shows_and_say_what_is_missing() {
        let disks = FakeDisks::default();
        disks.font_files.borrow_mut().extend([
            ("segoeui.ttf".to_owned(), vec!["Segoe UI".to_owned()]),
            ("cantarell.ttf".to_owned(), vec!["Cantarell".to_owned()]),
        ]);
        let fonts = FontsService::new(&disks);
        let before = fonts.status(FontSystem::Windows).unwrap();
        assert!(!before.taken && before.missing.contains(&"Segoe UI".to_owned()));
        let after = fonts
            .take(FontSystem::Windows, &["/fonts".into()])
            .unwrap()
            .unwrap();
        assert!(after.taken && after.base_found == 1 && !after.missing.contains(&"Segoe UI".to_owned()));
        assert_eq!(fonts.status(FontSystem::Windows).unwrap(), after);
        assert_eq!(
            disks.fonts(FontSystem::Windows).unwrap().unwrap().families,
            ["Segoe UI"],
            "a Linux font is not a Windows one"
        );
        // Nothing of macOS there: nothing taken.
        assert_eq!(fonts.take(FontSystem::MacOs, &["/fonts".into()]).unwrap(), None);
        assert!(!fonts.status(FontSystem::MacOs).unwrap().taken);
    }
}
