//! A project's life on the host while its machine runs: connect, read everything
//! once, then a cycle only when a watcher names something that changed (on either
//! side): an idle project costs nothing. A stop asks for a last cycle, whose outcome
//! is recorded.

use std::io;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::client::{Conn, Seen};
use crate::engine::{Changes, Engine, Project, Status, Stop};
use crate::ignore::Ignore;
use crate::watch::Watch;

/// After a change was refused (a path changed meanwhile), the next cycle comes soon.
const SOON: Duration = Duration::from_millis(200);
/// Pause before connecting again after the link broke or could not be made; it
/// doubles with each failure in a row, up to [`RECONNECT_LONGEST`].
const RECONNECT_FIRST: Duration = Duration::from_secs(1);
const RECONNECT_LONGEST: Duration = Duration::from_secs(30);
/// A link that served this long was a good one: its end starts the pauses over.
const LINK_STABLE: Duration = Duration::from_secs(10);
/// Without notices, a full read this often anyway, in case a watcher missed
/// something (the Mac slept, a volume came back): rare enough to cost nothing.
const IDLE: Duration = Duration::from_secs(10 * 60);
/// A watch reports only what changes once it runs, and `FSEvents` takes a moment to
/// start delivering: one more full read this long after a start or reconnect
/// catches what changed meanwhile.
const CATCH_UP: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub enum Wake {
    /// Something changed on the host: these paths, or (`None`) too much to list.
    Host(Option<Vec<String>>),
    /// The same on the guest.
    Guest(Option<Vec<String>>),
    /// The guest's version of a file waiting for review, for the person to look at.
    Look(String, Sender<Result<Seen, String>>),
    /// The person looked at a file waiting for review: apply the guest's version if
    /// it still has this hash (the answer says whether it did).
    Accept {
        path: String,
        hash: String,
        done: Sender<Result<(), String>>,
    },
    /// The guest's notices ended (on the connection with this number): without them
    /// its changes would wait for the next full read, so the sync connects again.
    NoticesEnded(u64),
    /// Run a last cycle, answer whether everything was synced, and end.
    Finish(Sender<bool>),
    /// End now.
    Stop,
}

fn now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// Both streams: the one for cycles, and the one whose notices wake this loop (with
/// a handle that closes it, which also ends the guest's watch). Its end, however
/// it comes, is told as connection `number`'s.
fn connect(
    project: &Project,
    dial: &impl Fn() -> io::Result<UnixStream>,
    wake: &Sender<Wake>,
    number: u64,
) -> io::Result<(Conn, UnixStream)> {
    let conn = Conn::open(dial()?, &project.name, &project.ignore, false).map_err(io::Error::other)?;
    let stream = dial()?;
    let closer = stream.try_clone()?;
    let notices = Conn::open(stream, &project.name, &project.ignore, true).map_err(io::Error::other)?;
    let wake = wake.clone();
    std::thread::Builder::new()
        .name("sync-notices".into())
        .spawn(move || {
            notices.notices(|paths| wake.send(Wake::Guest(paths)).is_ok());
            let _ = wake.send(Wake::NoticesEnded(number));
        })?;
    Ok((conn, closer))
}

/// The streams to the guest while connected. Connections are numbered, so an old
/// one's ended notices are not taken for the present one's.
struct Link {
    conn: Option<Conn>,
    notices: Option<UnixStream>,
    number: u64,
    /// When the link was made, while it is up.
    up_since: Option<Instant>,
    /// Not before this is the next connect tried (none: at once).
    retry_at: Option<Instant>,
    /// The pause after the next failure.
    pause: Duration,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            conn: None,
            notices: None,
            number: 0,
            up_since: None,
            retry_at: None,
            pause: RECONNECT_FIRST,
        }
    }
}

impl Link {
    /// Whether a connect may be tried at `now`.
    fn due_at(&self, now: Instant) -> bool {
        self.retry_at.is_none_or(|at| now >= at)
    }

    /// Remaining wait before the next connect attempt (zero if due now).
    fn wait_until(&self, now: Instant) -> Duration {
        self.retry_at
            .map_or(Duration::ZERO, |at| at.saturating_duration_since(now))
    }

    /// Waits out the pause before the next connect, and lengthens the one after;
    /// a link that served well first starts the pauses over.
    fn pause_before_retry(&mut self, now: Instant) {
        if self
            .up_since
            .take()
            .is_some_and(|at| now.saturating_duration_since(at) >= LINK_STABLE)
        {
            self.pause = RECONNECT_FIRST;
        }
        self.retry_at = Some(now + self.pause);
        self.pause = self.pause.saturating_mul(2).min(RECONNECT_LONGEST);
    }

    /// Connects both streams; the next read is whole.
    fn open(
        &mut self,
        engine: &mut Engine,
        dial: &impl Fn() -> io::Result<UnixStream>,
        wake: &Sender<Wake>,
    ) -> bool {
        self.number += 1;
        match connect(engine.project(), dial, wake, self.number) {
            Ok((c, n)) => {
                self.conn = Some(c);
                self.notices = Some(n);
                self.up_since = Some(Instant::now());
                self.retry_at = None;
                engine.reconnected();
                true
            }
            Err(e) => {
                engine.set_error(Some(Stop::Unreachable(e.to_string())));
                self.pause_before_retry(Instant::now());
                false
            }
        }
    }

    /// Drops both streams (closing the notices' also ends the guest's watch). The
    /// notices that end by it are not the next link's: the number moves on.
    fn close(&mut self) {
        self.conn = None;
        if let Some(s) = self.notices.take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
            self.number += 1;
            self.pause_before_retry(Instant::now());
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.close();
    }
}

/// Answers one of the person's asks.
fn answer(engine: &mut Engine, link: &mut Link, ask: Wake) {
    match ask {
        Wake::Accept { path, hash, done } => {
            let _ = done.send(engine.accept(&path, &hash));
        }
        Wake::Look(path, done) => {
            let seen = match link.conn.as_mut() {
                Some(c) => match engine.look_at(c, &path) {
                    Ok(res) => res,
                    Err(e) => {
                        let msg = e.to_string();
                        engine.set_error(Some(Stop::Broke(msg.clone())));
                        link.close();
                        Err(msg)
                    }
                },
                None => Err("the machine cannot be reached".to_owned()),
            };
            let _ = done.send(seen);
        }
        _ => {}
    }
}

/// What woke the loop, with everything else already waiting.
#[derive(Default)]
struct Woken {
    host: Option<Changes>,
    guest: Option<Changes>,
    finish: Option<Sender<bool>>,
    /// The connections whose notices ended.
    notices_ended: Vec<u64>,
    /// The person's asks: looks at and accepts of files waiting for review.
    asks: Vec<Wake>,
    stop: bool,
}

impl Woken {
    fn take(&mut self, w: Wake) {
        match w {
            Wake::Host(p) => self.host.get_or_insert(Changes::Nothing).add(p),
            Wake::Guest(p) => self.guest.get_or_insert(Changes::Nothing).add(p),
            Wake::NoticesEnded(n) => self.notices_ended.push(n),
            Wake::Finish(done) => self.finish = Some(done),
            ask @ (Wake::Accept { .. } | Wake::Look(..)) => self.asks.push(ask),
            Wake::Stop => self.stop = true,
        }
    }
}

/// Runs until [`Wake::Stop`] or [`Wake::Finish`] (or the sender side is gone).
/// `dial` opens a stream to the guest's sync server; `report` gets every status.
pub fn run(
    project: Project,
    dial: impl Fn() -> io::Result<UnixStream>,
    wake_tx: &Sender<Wake>,
    wake: &Receiver<Wake>,
    report: impl Fn(&Status),
) {
    let mut engine = Engine::new(project);
    engine.finished(false);
    let tx = wake_tx.clone();
    let host_watch = Watch::spawn(
        "sync-watch",
        engine.project().host_dir.clone(),
        Ignore::with(&engine.project().ignore),
        move |paths| tx.send(Wake::Host(paths)).is_ok(),
    );
    let mut link = Link::default();
    let mut wait = Duration::ZERO;
    let mut catch_up: Option<Instant> = None;
    // The first cycle reads everything.
    let mut pending = Woken {
        host: Some(Changes::All),
        guest: Some(Changes::All),
        ..Woken::default()
    };
    loop {
        match wake.recv_timeout(wait) {
            Ok(w) => pending.take(w),
            Err(RecvTimeoutError::Timeout) if wait == IDLE => {
                pending.host = Some(Changes::All);
                pending.guest = Some(Changes::All);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if catch_up.is_some_and(|at| Instant::now() >= at) {
            catch_up = None;
            pending.host = Some(Changes::All);
            pending.guest = Some(Changes::All);
            engine.reconnected();
        }
        // Notices that came meanwhile are covered by this cycle.
        while let Ok(w) = wake.try_recv() {
            pending.take(w);
        }
        if pending.stop {
            break;
        }
        // The guest's watch is gone while the cycle stream lives: connect both again
        // (after the pause: a watch that cannot start must not make a busy loop).
        let ended = pending.notices_ended.drain(..).any(|n| n == link.number);
        if ended && link.conn.is_some() {
            link.close();
            engine.set_error(Some(Stop::Broke("its change notices ended".to_owned())));
        }
        if pending.finish.is_some() {
            // The last one reads everything: a change just made may not be noticed yet.
            pending.host = Some(Changes::All);
            pending.guest = Some(Changes::All);
            engine.reconnected();
        }
        // A last cycle does not wait for the pause.
        if link.conn.is_none()
            && (link.due_at(Instant::now()) || pending.finish.is_some())
            && link.open(&mut engine, &dial, wake_tx)
        {
            catch_up = Some(Instant::now() + CATCH_UP);
        }
        for ask in pending.asks.drain(..) {
            answer(&mut engine, &mut link, ask);
        }
        wait = IDLE;
        let mut complete = false;
        if let Some(c) = link.conn.as_mut() {
            let host = pending.host.take().unwrap_or(Changes::Nothing);
            let guest = pending.guest.take().unwrap_or(Changes::Nothing);
            match engine.cycle(c, now_s(), host, guest) {
                Ok(done) => {
                    complete = done.refused == 0 && engine.status().error.is_none();
                    if let Some(next) = engine.next_try() {
                        wait = next.max(SOON);
                    }
                }
                Err(e) => {
                    engine.set_error(Some(Stop::Broke(e.to_string())));
                    link.close();
                }
            }
        }
        if let Some(at) = catch_up {
            wait = wait.min(at.saturating_duration_since(Instant::now()));
        }
        if link.conn.is_none() {
            wait = link.wait_until(Instant::now());
        }
        report(engine.status());
        if let Some(done) = pending.finish.take() {
            engine.finished(complete);
            let _ = done.send(complete);
            break;
        }
    }
    engine.save();
    link.close();
    host_watch.stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_pause_doubles_to_longest_and_resets_after_stable_link() {
        let mut link = Link::default();
        let mut now = Instant::now();
        assert!(link.due_at(now));
        assert_eq!(link.wait_until(now), Duration::ZERO);

        // Consecutive failures double from 1 s up to 30 s and hold there.
        for expected in [1, 2, 4, 8, 16, 30, 30] {
            let expected = Duration::from_secs(expected);
            link.pause_before_retry(now);
            assert_eq!(link.wait_until(now), expected);
            assert!(!link.due_at(now + expected.saturating_sub(Duration::from_millis(1))));
            now += expected;
            assert!(link.due_at(now));
            assert_eq!(link.wait_until(now), Duration::ZERO);
        }

        // A link that drops before LINK_STABLE keeps the longest pause.
        link.up_since = Some(now);
        now += LINK_STABLE - Duration::from_secs(1);
        link.pause_before_retry(now);
        assert_eq!(link.wait_until(now), RECONNECT_LONGEST);

        // A link that stays up for LINK_STABLE starts the pauses over.
        now += RECONNECT_LONGEST;
        link.up_since = Some(now);
        now += LINK_STABLE;
        link.pause_before_retry(now);
        assert_eq!(link.wait_until(now), RECONNECT_FIRST);
    }
}
