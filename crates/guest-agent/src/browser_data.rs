//! The browser's data (ADR 0013): its cookies out and in, and data cleared,
//! in its profile folder while it is closed. The work runs as the profile's
//! user with the tools of the browser's layer (`sqlite3`), in a namespace of its
//! own. Cookies go to `sqlite3` on its input as one quoted SQL string, never
//! on a command line; what fails is logged in fixed words only (`work`), and
//! the host hears only that it failed. It runs on the browser's lane, ended at
//! its deadline with every program it started.

use std::fmt;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{ClearKind, Cookie, DataAnswer, DataAsk, DataRefusal};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::browser::Browser;
use crate::browser_layer::mount_layer;
use crate::browser_outcome::NoLayer;
use crate::browser_plan::{DATA_SCRIPT, LAYER_DIR, PROFILE_SUBDIR, ROOT_DIR};
use crate::browser_rows::{
    COOKIES_SCHEMA, EXPIRY_MS_SCHEMA, EXPORT_SQL, HISTORY_SQL, IMPORT_HEAD, IMPORT_TAIL, SCHEME_HTTP,
    SCHEME_HTTPS, SESSION_SECONDS, cookie, files, quoted, same_site_code,
};
use crate::browser_snapshot::{BackupAttempt, CookieSnapshot, sqlite_backup_sql};
use crate::work::{Deadline, output_by};

/// Runs `ask` within `deadline`. Strictly read-only cookie export works even
/// while the browser is open (via a private WAL-safe snapshot); mutating
/// operations (`ImportCookies`, `Clear`) require the browser to be closed.
pub fn work(browser: &Browser, ask: DataAsk, deadline: &Deadline) -> Result<DataAnswer> {
    let mutating = match ask {
        DataAsk::ExportCookies => {
            return browser.with_profile(|user, uid, gid, home| {
                Data {
                    browser,
                    user,
                    home,
                    deadline,
                }
                .export_live(uid, gid)
                .map(|cookies| DataAnswer::Cookies { cookies })
                .context("export the cookies")
            });
        }
        DataAsk::ImportCookies { cookies } => MutatingAsk::ImportCookies(cookies),
        DataAsk::Clear { kinds } => MutatingAsk::Clear(kinds),
    };
    browser
        .closed(|user, home| {
            Data {
                browser,
                user,
                home,
                deadline,
            }
            .run(mutating)
        })
        .ok_or(Refused(DataRefusal::BrowserRunning))?
}

enum MutatingAsk {
    ImportCookies(Vec<Cookie>),
    Clear(Vec<ClearKind>),
}

/// What the host hears of a failure of [`work`].
pub fn refusal(e: &anyhow::Error) -> DataRefusal {
    if e.downcast_ref::<NoLayer>().is_some() {
        return DataRefusal::NoBrowser;
    }
    e.downcast_ref::<Refused>().map_or(DataRefusal::Failed, |r| r.0)
}

/// The work was refused, not tried.
#[derive(Debug)]
pub struct Refused(pub DataRefusal);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "refused: {:?}", self.0)
    }
}

impl std::error::Error for Refused {}

struct Data<'a> {
    browser: &'a Browser,
    user: &'a str,
    home: &'a Path,
    deadline: &'a Deadline,
}

impl Data<'_> {
    fn run(&self, ask: MutatingAsk) -> Result<DataAnswer> {
        mount_layer(self.deadline).context("the browser's layer")?;
        match ask {
            MutatingAsk::ImportCookies(cookies) => self
                .import(&cookies)
                .map(|count| DataAnswer::Imported { count })
                .context("import the cookies"),
            MutatingAsk::Clear(kinds) => {
                for kind in kinds {
                    self.clear(kind).context("clear the data")?;
                }
                Ok(DataAnswer::Cleared)
            }
        }
    }

    fn export_live(&self, uid: u32, gid: u32) -> Result<Vec<Cookie>> {
        mount_layer(self.deadline).context("the browser's layer")?;
        let Some(snapshot) =
            CookieSnapshot::take_with(self.home, uid, gid, |src, dst| self.sqlite_backup(src, dst))?
        else {
            return Ok(Vec::new());
        };
        self.export_from_snapshot(snapshot.db_path())
    }

    /// Runs `sqlite3`'s online `.backup` inside the browser layer as the
    /// profile user so live WAL cookies are snapshotted without checkpoint races.
    fn sqlite_backup(&self, src: &Path, dst: &Path) -> Result<BackupAttempt> {
        let sql = sqlite_backup_sql(dst)?;
        self.sql_at(src, &sql, false)?;
        Ok(BackupAttempt::BackedUp)
    }

    fn profile(&self, name: &str) -> String {
        self.home
            .join(PROFILE_SUBDIR)
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    fn exists(&self, name: &str) -> bool {
        self.home.join(PROFILE_SUBDIR).join(name).exists()
    }

    /// `sqlite3` on the profile's `db` running `sql`, given on its input; its
    /// output (`-json`: rows as a JSON array, or nothing).
    fn sql(&self, db: &str, sql: &str, json_out: bool) -> Result<Vec<u8>> {
        let db = self.home.join(PROFILE_SUBDIR).join(db);
        self.sql_at(&db, sql, json_out)
    }

    /// `sqlite3` on an explicit database `path`.
    fn sql_at(&self, db: &Path, sql: &str, json_out: bool) -> Result<Vec<u8>> {
        let db = db.to_string_lossy();
        let mut args = vec!["sqlite3", "-bail"];
        if json_out {
            args.push("-json");
        }
        args.push(&db);
        self.as_user(&args, Some(sql.as_bytes()))
    }

    fn export_from_snapshot(&self, db: &Path) -> Result<Vec<Cookie>> {
        if !db.exists() {
            return Ok(Vec::new());
        }
        let ms = self.expiry_in_ms_at(db, true)?;
        let query = format!("PRAGMA query_only = ON;\n{EXPORT_SQL}");
        let out = self.sql_at(db, &query, true)?;
        if out.iter().all(u8::is_ascii_whitespace) {
            return Ok(Vec::new());
        }
        let rows: Vec<Value> = serde_json::from_slice(&out).context("read the cookie rows")?;
        Ok(rows.iter().filter_map(|r| cookie(r, ms)).collect())
    }

    fn import(&self, cookies: &[Cookie]) -> Result<u32> {
        if !self.exists("cookies.sqlite") {
            // A browser that never started has no profile folder yet.
            self.browser
                .profile_folder()
                .context("the browser's profile folder")?;
            self.sql("cookies.sqlite", COOKIES_SCHEMA, false)?;
        }
        let unit = if self.expiry_in_ms()? { 1000 } else { 1 };
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
        let seconds = i64::try_from(now.as_secs())?;
        let micros = i64::try_from(now.as_micros())?;
        let rows: Vec<Value> = cookies
            .iter()
            .map(|c| {
                json!({
                    "host": c.host(), "path": c.path(), "name": c.name(), "value": c.value(),
                    "expiry": c.expiry().unwrap_or(seconds + SESSION_SECONDS).saturating_mul(unit),
                    "secure": i64::from(c.secure()), "http_only": i64::from(c.http_only()),
                    "same_site": same_site_code(c.same_site()),
                    "scheme": if c.secure() { SCHEME_HTTPS } else { SCHEME_HTTP | SCHEME_HTTPS },
                    "now": micros,
                })
            })
            .collect();
        let rows = quoted(&serde_json::to_string(&rows)?)?;
        self.sql(
            "cookies.sqlite",
            &format!("{IMPORT_HEAD}{rows}{IMPORT_TAIL}"),
            false,
        )?;
        Ok(u32::try_from(cookies.len())?)
    }

    fn expiry_in_ms(&self) -> Result<bool> {
        let db = self.home.join(PROFILE_SUBDIR).join("cookies.sqlite");
        self.expiry_in_ms_at(&db, false)
    }

    fn expiry_in_ms_at(&self, db: &Path, query_only: bool) -> Result<bool> {
        let sql = if query_only {
            "PRAGMA query_only = ON;\nPRAGMA user_version;"
        } else {
            "PRAGMA user_version;"
        };
        let out = self.sql_at(db, sql, false)?;
        let version: i64 = String::from_utf8_lossy(&out)
            .trim()
            .parse()
            .context("the cookie schema")?;
        Ok(version >= EXPIRY_MS_SCHEMA)
    }

    fn clear(&self, kind: ClearKind) -> Result<()> {
        match kind {
            ClearKind::Cookies if self.exists("cookies.sqlite") => {
                self.sql("cookies.sqlite", "DELETE FROM moz_cookies;", false)?;
            }
            ClearKind::History if self.exists("places.sqlite") => {
                self.sql("places.sqlite", HISTORY_SQL, false)?;
            }
            _ => {}
        }
        let paths: Vec<String> = files(kind).iter().map(|f| self.profile(f)).collect();
        if !paths.is_empty() {
            let mut args = vec!["rm", "-rf", "--"];
            args.extend(paths.iter().map(String::as_str));
            self.as_user(&args, None)?;
        }
        Ok(())
    }

    /// Runs `args` in the browser's root as the user, `input` on its standard
    /// input; its output. A failure says the program and its last line of
    /// errors, never the input.
    fn as_user(&self, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>> {
        let home = self.home.to_string_lossy();
        let mut cmd = Command::new("unshare");
        cmd.args([
            "--mount",
            "--propagation",
            "private",
            "--",
            "sh",
            "-c",
            DATA_SCRIPT,
            "sh",
        ])
        .args([LAYER_DIR, ROOT_DIR, self.user, &home])
        .args(args);
        let out = output_by(&mut cmd, input.map(<[u8]>::to_vec), self.deadline)
            .with_context(|| format!("run {}", args[0]))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
            bail!(
                "{} failed ({}): {}",
                args[0],
                out.status,
                last.chars().take(200).collect::<String>()
            );
        }
        Ok(out.stdout)
    }
}
