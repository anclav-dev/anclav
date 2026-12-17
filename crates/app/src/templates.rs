//! User-saved profile templates: listing, saving and deleting under an
//! exclusive lock (`TemplateStore::lock`).

use anclav_domain::{
    BrowserOs, Location, ProfileTemplate, ResourceError, Resources, TEMPLATES_MAX, TemplateError,
    TemplateExit, TemplateId, TemplateName,
};
use rand::Rng;

use crate::error::{AppError, StepExt};
use crate::ports::PortResult;

const MIN_TEMPLATE_CORES: u8 = 1;
const MIN_TEMPLATE_MEMORY_MIB: u32 = 512;
const MIN_TEMPLATE_DISK_MIB: u32 = 8 * 1024;

fn validate_template_resources(resources: Resources) -> Result<(), AppError> {
    if resources.cores < MIN_TEMPLATE_CORES {
        return Err(ResourceError::Cores { max: u8::MAX }.into());
    }
    if resources.memory_mib < MIN_TEMPLATE_MEMORY_MIB {
        return Err(ResourceError::Memory {
            min: MIN_TEMPLATE_MEMORY_MIB,
            max: u32::MAX,
        }
        .into());
    }
    if resources.disk_mib < MIN_TEMPLATE_DISK_MIB {
        return Err(ResourceError::Disk {
            min: MIN_TEMPLATE_DISK_MIB,
            max: u32::MAX,
        }
        .into());
    }
    Ok(())
}

/// Exclusive lock over the templates list, held until dropped ([`TemplateStore::lock`]).
#[must_use = "the lock is released when this is dropped"]
pub struct TemplateLock {
    _guard: Box<dyn std::any::Any>,
}

impl TemplateLock {
    /// Holds `guard` (whatever keeps the adapter's lock) until dropped.
    pub fn new(guard: impl std::any::Any) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

impl std::fmt::Debug for TemplateLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TemplateLock")
    }
}

/// Where the person's profile templates are persisted.
pub trait TemplateStore {
    fn list(&self) -> PortResult<Vec<ProfileTemplate>>;
    /// Made under the templates' lock only: the store checks the data's format there.
    fn save_all(&self, templates: &[ProfileTemplate]) -> PortResult<()>;
    /// Waits for, then holds, exclusive access to the templates list so concurrent
    /// edits cannot lose updates.
    fn lock(&self) -> PortResult<TemplateLock>;
}

/// Parameters for saving a new custom profile template.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent template module and encryption flags"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveTemplateInput {
    pub name: String,
    pub location: Location,
    pub encrypted: bool,
    pub exit: TemplateExit,
    pub resources: Resources,
    pub browser_enabled: bool,
    pub browser_os: Option<BrowserOs>,
    pub browser_match_device: bool,
    pub persona_enabled: bool,
    pub agents_enabled: bool,
    pub vault_enabled: bool,
}

#[derive(Debug)]
pub struct TemplateService<'a, T> {
    templates: &'a T,
}

impl<'a, T: TemplateStore> TemplateService<'a, T> {
    pub fn new(templates: &'a T) -> Self {
        Self { templates }
    }

    pub fn list(&self) -> Result<Vec<ProfileTemplate>, AppError> {
        self.templates.list().step("list templates")
    }

    pub fn save(&self, input: SaveTemplateInput, rng: &mut impl Rng) -> Result<ProfileTemplate, AppError> {
        let name = TemplateName::parse(&input.name)?;
        validate_template_resources(input.resources)?;
        let _lock = self.templates.lock().step("lock templates")?;
        let mut all = self.list()?;
        if all.len() >= TEMPLATES_MAX {
            return Err(TemplateError::TooMany { max: TEMPLATES_MAX }.into());
        }
        if all.iter().any(|t| t.name.eq_ignore_case(&name)) {
            return Err(TemplateError::DuplicateName(name.to_string()).into());
        }
        let id = loop {
            let candidate = TemplateId::generate(rng);
            if !all.iter().any(|t| t.id == candidate) {
                break candidate;
            }
        };
        let browser_enabled = input.browser_enabled;
        let template = ProfileTemplate {
            id,
            name,
            encrypted: input.encrypted,
            location: input.location,
            exit: input.exit,
            resources: input.resources,
            browser_enabled,
            browser_os: browser_enabled.then_some(input.browser_os).flatten(),
            browser_match_device: browser_enabled && input.browser_match_device,
            persona_enabled: input.persona_enabled,
            agents_enabled: input.agents_enabled,
            vault_enabled: input.vault_enabled,
        };
        all.push(template.clone());
        self.templates.save_all(&all).step("save templates")?;
        Ok(template)
    }

    pub fn delete(&self, id: &TemplateId) -> Result<(), AppError> {
        let _lock = self.templates.lock().step("lock templates")?;
        let mut all = self.list()?;
        let before = all.len();
        all.retain(|t| &t.id != id);
        if all.len() == before {
            return Err(AppError::TemplateNotFound(id.clone()));
        }
        self.templates.save_all(&all).step("save templates")
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[derive(Default)]
    struct FakeTemplates {
        items: RefCell<Vec<ProfileTemplate>>,
        locks_taken: Cell<usize>,
        held: Rc<Cell<bool>>,
    }

    struct HeldGuard(Rc<Cell<bool>>);

    impl Drop for HeldGuard {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }

    impl TemplateStore for FakeTemplates {
        fn list(&self) -> PortResult<Vec<ProfileTemplate>> {
            Ok(self.items.borrow().clone())
        }
        fn save_all(&self, templates: &[ProfileTemplate]) -> PortResult<()> {
            assert!(self.held.get(), "save_all must run under template lock");
            *self.items.borrow_mut() = templates.to_vec();
            Ok(())
        }
        fn lock(&self) -> PortResult<TemplateLock> {
            assert!(!self.held.get(), "re-entrant template lock would deadlock");
            self.locks_taken.set(self.locks_taken.get() + 1);
            self.held.set(true);
            Ok(TemplateLock::new(HeldGuard(self.held.clone())))
        }
    }

    fn sample_input(name: &str) -> SaveTemplateInput {
        SaveTemplateInput {
            name: name.into(),
            location: Location::Local,
            encrypted: true,
            exit: TemplateExit::System,
            resources: Resources::default(),
            browser_enabled: true,
            browser_os: Some(BrowserOs::Windows),
            browser_match_device: true,
            persona_enabled: true,
            agents_enabled: false,
            vault_enabled: true,
        }
    }

    #[test]
    fn templates_validate_uniqueness_limit_and_delete() {
        let store = FakeTemplates::default();
        let svc = TemplateService::new(&store);
        let mut rng = StdRng::seed_from_u64(3);

        let first = svc.save(sample_input("  Isolated EU  "), &mut rng).unwrap();
        assert_eq!(first.name.as_str(), "Isolated EU");
        // Local templates preserve the chosen encryption flag.
        assert!(first.encrypted);
        assert!(first.browser_enabled);
        assert!(first.persona_enabled);
        assert!(!first.agents_enabled);
        assert!(first.vault_enabled);

        assert!(matches!(
            svc.save(sample_input("isolated eu"), &mut rng),
            Err(AppError::Template(TemplateError::DuplicateName(n))) if n == "isolated eu"
        ));

        for i in 1..TEMPLATES_MAX {
            svc.save(sample_input(&format!("Tpl {i}")), &mut rng).unwrap();
        }
        assert!(matches!(
            svc.save(sample_input("Overflow"), &mut rng),
            Err(AppError::Template(TemplateError::TooMany { max: TEMPLATES_MAX }))
        ));

        svc.delete(&first.id).unwrap();
        assert_eq!(svc.list().unwrap().len(), TEMPLATES_MAX - 1);
        assert!(matches!(
            svc.delete(&first.id),
            Err(AppError::TemplateNotFound(id)) if id == first.id
        ));
    }

    #[test]
    fn templates_validate_resources_and_normalize_browser_fields_when_off() {
        let store = FakeTemplates::default();
        let svc = TemplateService::new(&store);
        let mut rng = StdRng::seed_from_u64(4);

        let mut bad_cores = sample_input("ZeroCores");
        bad_cores.resources.cores = 0;
        assert!(matches!(
            svc.save(bad_cores, &mut rng),
            Err(AppError::Resources(ResourceError::Cores { .. }))
        ));

        let mut bad_mem = sample_input("LowMem");
        bad_mem.resources.memory_mib = 256;
        assert!(matches!(
            svc.save(bad_mem, &mut rng),
            Err(AppError::Resources(ResourceError::Memory { .. }))
        ));

        let mut bad_disk = sample_input("LowDisk");
        bad_disk.resources.disk_mib = 4096;
        assert!(matches!(
            svc.save(bad_disk, &mut rng),
            Err(AppError::Resources(ResourceError::Disk { .. }))
        ));

        let mut no_browser = sample_input("CodeOnly");
        no_browser.browser_enabled = false;
        no_browser.browser_os = Some(BrowserOs::Windows);
        no_browser.browser_match_device = true;
        let saved = svc.save(no_browser, &mut rng).unwrap();
        assert!(!saved.browser_enabled);
        assert_eq!(saved.browser_os, None);
        assert!(!saved.browser_match_device);
    }
}
