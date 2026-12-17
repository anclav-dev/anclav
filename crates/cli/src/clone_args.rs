//! `anclav clone`'s arguments.

#[derive(clap::Args, Debug)]
pub(crate) struct CloneArgs {
    /// Source profile id.
    pub(crate) id: String,
    /// Optional display name for the clone (defaults to "<source> copy").
    pub(crate) name: Option<String>,
    /// Also the AI agents' other accounts (ADR 0037); by default the clone forgets them.
    #[arg(long)]
    pub(crate) with_accounts: bool,
}
