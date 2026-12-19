//! Which of the computer's tools the search knows, by set ([ADR 0037]): a
//! table, not code. A tool is found by its program's name on the person's
//! `PATH`, by an app in `/Applications`, by a folder in the home or by a fixed
//! place; nothing else is run or read to find it.
//!
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use serde::{Deserialize, Serialize};

/// The sets the app names; `custom` holds the person's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolSetId {
    Apple,
    Rust,
    Python,
    Node,
    Go,
    Java,
    Blender,
    Common,
    Custom,
}

impl ToolSetId {
    /// The id's word (the first part of a tool's id).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Apple => "apple",
            Self::Rust => "rust",
            Self::Python => "python",
            Self::Node => "node",
            Self::Go => "go",
            Self::Java => "java",
            Self::Blender => "blender",
            Self::Common => "common",
            Self::Custom => "custom",
        }
    }

    /// Every set in the order the app shows them.
    pub const ALL: [Self; 9] = [
        Self::Apple,
        Self::Rust,
        Self::Python,
        Self::Node,
        Self::Go,
        Self::Java,
        Self::Blender,
        Self::Common,
        Self::Custom,
    ];
}

/// What a tool is: a program the machine runs; a library, an SDK or a version
/// manager's folder the cage only reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    Program,
    Library,
    Sdk,
    Manager,
}

/// How a tool is found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locate {
    /// A program of this name in a folder of the person's `PATH` (the first one).
    OnPath(&'static str),
    /// An app bundle of this name in `/Applications` or `~/Applications` (macOS).
    App(&'static str),
    /// An app bundle relative to the active Apple developer dir (e.g. `Applications/Simulator.app`).
    AppleDeveloperApp(&'static str),
    /// A folder under the home (a version manager's).
    HomeDir(&'static str),
    /// The first of these places that exists.
    Fixed(&'static [&'static str]),
    /// The SDK `xcrun --sdk <name> --show-sdk-path` names (macOS).
    AppleSdk(&'static str),
}

/// One entry of the catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    pub set: ToolSetId,
    /// The name the person and the agent see (a program's: the command).
    pub name: &'static str,
    pub kind: ToolKind,
    pub locate: Locate,
}

const fn program(set: ToolSetId, name: &'static str) -> Known {
    Known {
        set,
        name,
        kind: ToolKind::Program,
        locate: Locate::OnPath(name),
    }
}

/// Every tool the search knows.
pub const CATALOGUE: &[Known] = &[
    // Development for Apple (macOS only: these places do not exist elsewhere).
    Known {
        set: ToolSetId::Apple,
        name: "Xcode",
        kind: ToolKind::Program,
        locate: Locate::App("Xcode.app"),
    },
    program(ToolSetId::Apple, "xcodebuild"),
    program(ToolSetId::Apple, "xcrun"),
    program(ToolSetId::Apple, "swift"),
    Known {
        set: ToolSetId::Apple,
        name: "Simulator",
        kind: ToolKind::Program,
        locate: Locate::AppleDeveloperApp("Applications/Simulator.app"),
    },
    Known {
        set: ToolSetId::Apple,
        name: "macOS SDK",
        kind: ToolKind::Sdk,
        locate: Locate::AppleSdk("macosx"),
    },
    Known {
        set: ToolSetId::Apple,
        name: "iOS SDK",
        kind: ToolKind::Sdk,
        locate: Locate::AppleSdk("iphoneos"),
    },
    Known {
        set: ToolSetId::Apple,
        name: "iOS Simulator SDK",
        kind: ToolKind::Sdk,
        locate: Locate::AppleSdk("iphonesimulator"),
    },
    // Rust.
    Known {
        set: ToolSetId::Rust,
        name: "rustup",
        kind: ToolKind::Manager,
        locate: Locate::HomeDir(".rustup/toolchains"),
    },
    program(ToolSetId::Rust, "cargo"),
    program(ToolSetId::Rust, "rustc"),
    // Python.
    Known {
        set: ToolSetId::Python,
        name: "pyenv",
        kind: ToolKind::Manager,
        locate: Locate::HomeDir(".pyenv/versions"),
    },
    program(ToolSetId::Python, "python3"),
    program(ToolSetId::Python, "uv"),
    // Node.
    Known {
        set: ToolSetId::Node,
        name: "nvm",
        kind: ToolKind::Manager,
        locate: Locate::HomeDir(".nvm/versions/node"),
    },
    program(ToolSetId::Node, "node"),
    program(ToolSetId::Node, "npm"),
    program(ToolSetId::Node, "pnpm"),
    program(ToolSetId::Node, "bun"),
    // Go, Java.
    program(ToolSetId::Go, "go"),
    program(ToolSetId::Java, "java"),
    program(ToolSetId::Java, "gradle"),
    program(ToolSetId::Java, "mvn"),
    // Blender: the app on macOS, the program elsewhere.
    Known {
        set: ToolSetId::Blender,
        name: "Blender",
        kind: ToolKind::Program,
        locate: Locate::App("Blender.app"),
    },
    program(ToolSetId::Blender, "blender"),
    // Common tools.
    Known {
        set: ToolSetId::Common,
        name: "Homebrew",
        kind: ToolKind::Manager,
        locate: Locate::Fixed(&["/opt/homebrew/Cellar", "/home/linuxbrew/.linuxbrew/Cellar"]),
    },
    program(ToolSetId::Common, "git"),
    program(ToolSetId::Common, "make"),
    program(ToolSetId::Common, "cmake"),
    program(ToolSetId::Common, "ninja"),
    program(ToolSetId::Common, "ffmpeg"),
];
