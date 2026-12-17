//! POSIX `/bin/sh` launcher snippets that point each harness at its active
//! account slot (ADR 0037).

use std::fmt::Write as _;

use super::Harness;
use super::account_sets::ACCOUNT_POINTER;

impl Harness {
    /// The launcher's lines that point the tool at the account in use, unless
    /// the person set its variable or CLI flag: the pointer holds a number from
    /// 2 to 99.
    pub fn account_launch(self) -> Option<String> {
        if !self.accounts_apart() {
            return None;
        }
        let dir = format!("$HOME/{}", self.accounts_dir());
        let mut s = String::new();
        // Cleared first: with no pointer, nothing of the caller's names the account.
        let _ = writeln!(s, "_account=");
        if self == Self::Antigravity {
            let _ = writeln!(s, "_agy_dir=");
        }
        let _ = writeln!(
            s,
            "{{ read -r _account < \"{dir}/{ACCOUNT_POINTER}\"; }} 2>/dev/null"
        );
        let _ = writeln!(s, "case \"$_account\" in");
        match self {
            Self::Antigravity => {
                let _ = writeln!(s, "  [2-9]|[1-9][0-9])");
                let _ = writeln!(s, "    _agy_skip=0");
                let _ = writeln!(s, "    case \"${{1-}}\" in help|version) _agy_skip=1 ;; esac");
                let _ = writeln!(s, "    for _arg in \"$@\"; do");
                let _ = writeln!(s, "      case \"$_arg\" in");
                let _ = writeln!(s, "        --) break ;;");
                let _ = writeln!(
                    s,
                    "        --gemini-dir|--gemini-dir=*|-gemini-dir|-gemini-dir=*|-h|--help|-v|-V|--version) _agy_skip=1; break ;;"
                );
                let _ = writeln!(s, "      esac");
                let _ = writeln!(s, "    done");
                let _ = writeln!(s, "    if [ \"$_agy_skip\" -eq 0 ]; then");
                let _ = writeln!(s, "      _agy_dir=\"{dir}/$_account\"");
                let _ = writeln!(s, "    fi");
                let _ = writeln!(s, "    unset _agy_skip ;;");
            }
            Self::Cursor => {
                let _ = writeln!(s, "  [2-9]|[1-9][0-9])");
                let _ = writeln!(
                    s,
                    "    if [ -z \"${{XDG_CONFIG_HOME+x}}\" ] && [ -z \"${{CURSOR_CONFIG_DIR+x}}\" ]; then"
                );
                let _ = writeln!(s, "      export XDG_CONFIG_HOME=\"{dir}/$_account\"");
                let _ = writeln!(s, "      export CURSOR_CONFIG_DIR=\"{dir}/$_account/cursor\"");
                let _ = writeln!(s, "    fi ;;");
            }
            Self::OpenCode => {
                let _ = writeln!(s, "  [2-9]|[1-9][0-9])");
                let _ = writeln!(
                    s,
                    "    if [ -z \"${{XDG_DATA_HOME+x}}\" ] && [ -z \"${{OPENCODE_DB+x}}\" ]; then"
                );
                let _ = writeln!(s, "      export XDG_DATA_HOME=\"{dir}/$_account\"");
                let _ = writeln!(s, "      unset OPENCODE_AUTH_CONTENT");
                let _ = writeln!(s, "    fi ;;");
            }
            _ => {
                let home = self.account_home()?;
                let _ = writeln!(
                    s,
                    "  [2-9]|[1-9][0-9]) [ -n \"${{{var}+x}}\" ] || export {var}=\"{dir}/$_account\" ;;",
                    var = home.var
                );
            }
        }
        let _ = writeln!(s, "esac");
        let _ = writeln!(s, "unset _account");
        Some(s)
    }
}
