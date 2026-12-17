//! Conversions from domain and filesystem error types into [`CommandError`],
//! kept apart from `error_codes.rs` so both stay well under the file-size cap.

use anclav_domain::{
    BlockedHost, CpuError, DeviceError, EndpointError, ExitError, Forbidden, NameError, PresetError,
    ProfileMetaError, ProfileNameError, ProjectError, ProviderError, ResourceError, VariableError,
};
use anclav_store_fs::ProjectFolderError;

use crate::error::{Code, CommandError, Field};

impl From<&ProfileNameError> for CommandError {
    fn from(e: &ProfileNameError) -> Self {
        let error = match e {
            ProfileNameError::Empty => Self::new(Code::NameEmpty),
            ProfileNameError::TooLong { max } => Self::new(Code::NameTooLong).with("max", max),
            ProfileNameError::Control => Self::new(Code::NameControl),
        };
        error.on(Field::Name)
    }
}

impl From<&ProfileMetaError> for CommandError {
    fn from(e: &ProfileMetaError) -> Self {
        match e {
            ProfileMetaError::NotesTooLong { max } => Self::new(Code::ProfileMeta)
                .with("why", "notesTooLong")
                .with("max", max),
            ProfileMetaError::TooManyTags { max } => Self::new(Code::ProfileMeta)
                .with("why", "tooManyTags")
                .with("max", max),
            ProfileMetaError::TagEmpty => Self::new(Code::ProfileMeta).with("why", "tagEmpty"),
            ProfileMetaError::TagTooLong { max } => Self::new(Code::ProfileMeta)
                .with("why", "tagTooLong")
                .with("max", max),
            ProfileMetaError::TagInvalid => Self::new(Code::ProfileMeta).with("why", "tagInvalid"),
        }
    }
}

/// A host name or user as typed into its field.
impl From<NameError> for CommandError {
    fn from(e: NameError) -> Self {
        match e {
            NameError::Hostname => Self::new(Code::Hostname).on(Field::Hostname),
            NameError::UserName => Self::new(Code::User).on(Field::User),
            NameError::ReservedUser(name) => Self::new(Code::ReservedUser).with("name", name).on(Field::User),
            NameError::Timezone => Self::new(Code::Timezone),
            NameError::Locale => Self::new(Code::Locale),
        }
    }
}

/// An own CPU identity as typed into its field.
impl From<CpuError> for CommandError {
    fn from(e: CpuError) -> Self {
        let code = match e {
            CpuError::BadMidr => Code::Midr,
            CpuError::Apple => Code::MidrApple,
        };
        Self::new(code).on(Field::Midr)
    }
}

impl From<&DeviceError> for CommandError {
    fn from(e: &DeviceError) -> Self {
        match e {
            DeviceError::Timezone(_) => Self::new(Code::Timezone),
            DeviceError::Locale(_) => Self::new(Code::Locale),
            DeviceError::RootUser => Self::new(Code::RootUser),
        }
    }
}

impl From<&ResourceError> for CommandError {
    fn from(e: &ResourceError) -> Self {
        match e {
            ResourceError::Cores { max } => Self::new(Code::Cores).with("max", max),
            ResourceError::Memory { min, max } => Self::new(Code::Memory).with("min", min).with("max", max),
            ResourceError::Disk { min, max } => Self::new(Code::Disk).with("min", min).with("max", max),
        }
    }
}

impl From<&ProjectError> for CommandError {
    fn from(e: &ProjectError) -> Self {
        match e {
            ProjectError::BadName => Self::new(Code::ProjectName),
            ProjectError::NotAbsolute => Self::new(Code::ProjectFolder),
            ProjectError::BadPattern => Self::new(Code::IgnorePattern),
            ProjectError::NameTaken(name) => Self::new(Code::ProjectExists).with("name", name),
            ProjectError::Overlaps(folder, project) => Self::new(Code::ProjectOverlaps)
                .with("folder", folder)
                .with("project", project),
            ProjectError::NotFound(name) => Self::new(Code::ProjectNotFound).with("name", name),
            ProjectError::NotInProject(path) => Self::new(Code::NotInProject).with("path", path),
            ProjectError::Forbidden(folder, why) => Self::new(match why {
                Forbidden::Home => Code::ProjectHome,
                Forbidden::OwnData => Code::ProjectOwnData,
                Forbidden::KeysOrSystem | Forbidden::OutsideHome | Forbidden::PersonalFolder => {
                    Code::ProjectKeys
                }
            })
            .with("folder", folder),
        }
    }
}

impl From<ProjectFolderError> for CommandError {
    fn from(e: ProjectFolderError) -> Self {
        match e {
            ProjectFolderError::Missing(folder, _) => Self::new(Code::Missing).with("path", folder.display()),
            ProjectFolderError::NotAFolder(folder) => {
                Self::new(Code::NotAFolder).with("path", folder.display())
            }
            ProjectFolderError::OverlapsData => Self::new(Code::ProjectOwnData).with("folder", ""),
            ProjectFolderError::Forbidden(e) => (&e).into(),
        }
    }
}

impl From<&PresetError> for CommandError {
    fn from(e: &PresetError) -> Self {
        match e {
            PresetError::BadHost => Self::new(Code::BlockedHost),
            PresetError::Wildcard(host) => {
                Self::new(Code::BlockedWildcard).with("host", BlockedHost::readable(host))
            }
            PresetError::TooBroad(host) => {
                Self::new(Code::TooBroad).with("host", BlockedHost::readable(host))
            }
            PresetError::BadVariable => Self::new(Code::EnvVariable),
            PresetError::UnknownPreset(preset) => Self::internal(format!("unknown preset {preset}")),
            PresetError::ByPreset { host, preset } => Self::new(Code::ByPreset)
                .with("host", BlockedHost::readable(host))
                .with("preset", preset),
            PresetError::NotBlocked(host) => {
                Self::new(Code::NotBlocked).with("host", BlockedHost::readable(host))
            }
        }
    }
}

impl From<&ProviderError> for CommandError {
    fn from(e: &ProviderError) -> Self {
        match e {
            ProviderError::Unknown(id) => Self::internal(format!("unknown provider {id}")),
            ProviderError::BadKey => Self::new(Code::ApiKey),
        }
    }
}

pub(super) const fn sync_refusal(why: anclav_domain::SyncRefusal) -> &'static str {
    use anclav_domain::SyncRefusal as R;
    match why {
        R::DiskFull => "diskFull",
        R::NameTooLong => "nameTooLong",
        R::NotWritable => "notWritable",
        R::RecoveryFull => "recoveryFull",
        R::TooLargeToKeep => "tooLargeToKeep",
        R::Other => "other",
    }
}

pub(super) fn endpoint_why(e: &EndpointError) -> &'static str {
    match e {
        EndpointError::BadName => "name",
        EndpointError::Reserved(_) => "reserved",
        EndpointError::BadUrl(_) => "url",
        EndpointError::Local(_) => "local",
        EndpointError::Plain(_) => "plain",
        EndpointError::WrongPlace { .. } => "place",
        EndpointError::BadModel(_) => "model",
        EndpointError::TooManyModels => "models",
        EndpointError::TooMany => "count",
        EndpointError::Taken(_) => "taken",
        EndpointError::PortTaken(_) => "port",
        EndpointError::Unknown(_) | EndpointError::UnknownKind(_) => "unknown",
        EndpointError::NotAnthropic(_) => "notAnthropic",
        EndpointError::BadHeader(_) => "header",
        EndpointError::TooManyHeaders => "headers",
        EndpointError::BadList => "list",
    }
}

pub(super) fn variable_why(e: &VariableError) -> &'static str {
    match e {
        VariableError::BadName => "name",
        VariableError::System(_) => "system",
        VariableError::Taken(_) => "taken",
        VariableError::BadValue => "value",
    }
}

/// The owned forms the use cases' `?` meets.
macro_rules! by_ref {
    ($($error:ty),*) => {$(
        impl From<$error> for CommandError {
            fn from(e: $error) -> Self {
                Self::from(&e)
            }
        }
    )*};
}

by_ref!(
    ProfileNameError,
    ProfileMetaError,
    DeviceError,
    ResourceError,
    ProjectError,
    PresetError,
    ProviderError,
    ExitError
);
