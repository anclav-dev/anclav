//! Control handles for a running [`crate::Network`]: re-probing the exit,
//! asking where the exit is, and updating the active exit pin live.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::LocatedSink;
use crate::entry::EntryRuntime;
use crate::exit::{Exit, ExitError};
use crate::health::Probe;
#[cfg(feature = "test-peer")]
use crate::locate::PROVIDER_TIMEOUT;
use crate::locate::{self, ECHO, Echo, Location, NotFound, PROVIDERS, Verified};
use crate::pin::ExitPin;
use crate::stack::Stack;

/// Told once an asked check or pin change is in the status.
pub(crate) type Done = std::sync::mpsc::Sender<()>;
/// Told whether a live Tor circuit rotation applied (`true` for Tor exits).
pub(crate) type TorDone = std::sync::mpsc::Sender<bool>;

pub(crate) type Found = (Probe, Result<(), ExitError>, Option<Done>);

pub(crate) type LookupOutcome = Result<Verified, NotFound>;
/// Lookup outcome tagged with the [`Lookup`] generation that launched it.
pub(crate) type TaggedLookup = (u64, LookupOutcome);

/// Asks the running network to check its exit again: a proxy gets one
/// connection, no request; other exits have nothing to check.
#[derive(Debug, Clone)]
pub struct ExitCheck(pub(crate) mpsc::UnboundedSender<Done>);

/// A check of no network: nothing answers it.
impl Default for ExitCheck {
    fn default() -> Self {
        Self(mpsc::unbounded_channel().0)
    }
}

impl ExitCheck {
    /// Blocks until what the check found is in the status (told to the sink),
    /// at most `wait`. False when the network is gone or it took longer.
    pub fn run(&self, wait: Duration) -> bool {
        let (done, told) = std::sync::mpsc::channel();
        self.0.send(done).is_ok() && told.recv_timeout(wait).is_ok()
    }
}

/// Asks the running network where its exit is again (through it);
/// the answer goes to the network's [`LocatedSink`].
#[derive(Debug, Clone)]
pub struct Locate(pub(crate) mpsc::UnboundedSender<Done>);

/// A lookup of no network: nothing answers it.
impl Default for Locate {
    fn default() -> Self {
        Self(mpsc::unbounded_channel().0)
    }
}

impl Locate {
    /// Blocks until the lookup's answer went to the sink, at most `wait`. False
    /// when the network is gone or it took longer. A lookup that runs already
    /// is waited for, not made twice.
    pub fn run(&self, wait: Duration) -> bool {
        let (done, told) = std::sync::mpsc::channel();
        self.0.send(done).is_ok() && told.recv_timeout(wait).is_ok()
    }
}

/// Updates the running network's [`ExitPin`] live without restarting the VM.
#[derive(Debug, Clone)]
pub struct PinControl(pub(crate) mpsc::UnboundedSender<(ExitPin, Done)>);

/// A pin control of no network: nothing answers it.
impl Default for PinControl {
    fn default() -> Self {
        Self(mpsc::unbounded_channel().0)
    }
}

impl PinControl {
    /// Applies `pin` and blocks until the updated status has been emitted to
    /// the status sink, at most `wait`.
    pub fn set(&self, pin: ExitPin, wait: Duration) -> bool {
        let (done, told) = std::sync::mpsc::channel();
        self.0.send((pin, done)).is_ok() && told.recv_timeout(wait).is_ok()
    }
}

/// Rotates the running network's embedded Tor circuit isolation token live.
#[derive(Debug, Clone)]
pub struct TorControl(pub(crate) mpsc::UnboundedSender<TorDone>);

/// A Tor control of no network: nothing answers it.
impl Default for TorControl {
    fn default() -> Self {
        Self(mpsc::unbounded_channel().0)
    }
}

impl TorControl {
    /// Rotates to a fresh Tor circuit isolation token so new connections use a
    /// new exit circuit. Returns `Some(true)` if rotated, `Some(false)` if this
    /// network is not using Tor, or `None` if the network is gone / timed out.
    pub fn new_circuit(&self, wait: Duration) -> Option<bool> {
        let (done, told) = std::sync::mpsc::channel();
        self.0.send(done).ok()?;
        told.recv_timeout(wait).ok()
    }
}

/// The lookup of where the exit is, while one runs: its monotonic generation
/// (used to discard superseded outcomes) and who waits for its answer.
#[derive(Debug, Default)]
pub(crate) struct Lookup {
    generation: u64,
    /// The host networks' generation when the current lookup started.
    networks: u64,
    waiting: Option<Vec<Done>>,
    tunnel_generation: Option<u64>,
}

impl Lookup {
    /// Starts a lookup, or supersedes any in-flight one when `supersede` is true.
    pub(crate) fn trigger(
        &mut self,
        stack: &mut Stack,
        echo: Option<Echo>,
        done: Option<Done>,
        supersede: bool,
        found: &mpsc::UnboundedSender<TaggedLookup>,
        #[cfg(feature = "test-peer")] test_tls: Option<Arc<rustls::ClientConfig>>,
    ) {
        if supersede {
            self.restart(
                stack,
                echo,
                done,
                found,
                #[cfg(feature = "test-peer")]
                test_tls,
            );
        } else {
            self.start(
                stack,
                echo,
                done,
                found,
                #[cfg(feature = "test-peer")]
                test_tls,
            );
        }
    }

    /// Starts one unless one runs; `done` hears its end. A stream exit is
    /// asked on a task (with multi-provider cross-check while pinning is active),
    /// a tunnel by the stack itself.
    pub(crate) fn start(
        &mut self,
        stack: &mut Stack,
        echo: Option<Echo>,
        done: Option<Done>,
        found: &mpsc::UnboundedSender<TaggedLookup>,
        #[cfg(feature = "test-peer")] test_tls: Option<Arc<rustls::ClientConfig>>,
    ) {
        if let Some(waiting) = &mut self.waiting {
            waiting.extend(done);
            return;
        }
        self.launch(
            stack,
            echo,
            done.into_iter().collect(),
            found,
            #[cfg(feature = "test-peer")]
            test_tls,
        );
    }

    /// Invalidates any older in-flight lookup (bumping the monotonic generation)
    /// and starts a fresh lookup using the stack's current pin state and Tor
    /// isolation token. Existing waiters are carried onto the fresh lookup.
    pub(crate) fn restart(
        &mut self,
        stack: &mut Stack,
        echo: Option<Echo>,
        done: Option<Done>,
        found: &mpsc::UnboundedSender<TaggedLookup>,
        #[cfg(feature = "test-peer")] test_tls: Option<Arc<rustls::ClientConfig>>,
    ) {
        let mut waiters = self.waiting.take().unwrap_or_default();
        waiters.extend(done);
        self.tunnel_generation = None;
        stack.cancel_tunnel_locate();
        self.launch(
            stack,
            echo,
            waiters,
            found,
            #[cfg(feature = "test-peer")]
            test_tls,
        );
    }

    fn launch(
        &mut self,
        stack: &mut Stack,
        echo: Option<Echo>,
        waiters: Vec<Done>,
        found: &mpsc::UnboundedSender<TaggedLookup>,
        #[cfg(feature = "test-peer")] test_tls: Option<Arc<rustls::ClientConfig>>,
    ) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.networks = stack.guard().moves_now();
        let Some(echo) = echo else {
            for d in waiters {
                let _ = d.send(());
            }
            return;
        };
        self.waiting = Some(waiters);
        if stack.is_packet_exit() {
            let tls = {
                #[cfg(feature = "test-peer")]
                let custom = test_tls;
                #[cfg(not(feature = "test-peer"))]
                let custom: Option<Arc<rustls::ClientConfig>> = None;
                match custom {
                    Some(cfg) => Ok(cfg),
                    None => locate::trusted().map_err(|e| NotFound {
                        why: crate::Why::EchoUntrusted,
                        detail: format!("TLS: {e}"),
                    }),
                }
            };
            match tls {
                Ok(cfg) => {
                    self.tunnel_generation = Some(generation);
                    let _ = stack.locate_in_tunnel(echo, cfg);
                }
                Err(nf) => {
                    let _ = found.send((generation, Err(nf)));
                }
            }
            return;
        }
        let (exit, entry, found) = (stack.exit(), stack.entry(), found.clone());
        let (verify, guard) = (stack.pin_active(), stack.guard());
        tokio::spawn(async move {
            let outcome = run_stream_lookup(
                &exit,
                &entry,
                &echo,
                verify,
                #[cfg(feature = "test-peer")]
                test_tls,
            )
            .await;
            crate::locate_v4::learn(&exit, &entry, &outcome, &guard).await;
            let _ = found.send((generation, outcome));
        });
    }

    /// Completes a packet-exit tunnel lookup if its generation is still current.
    pub(crate) fn end_tunnel(
        &mut self,
        stack: &mut Stack,
        outcome: LookupOutcome,
        sink: Option<&LocatedSink>,
    ) {
        let Some(generation) = self.tunnel_generation.take() else {
            return;
        };
        self.end(stack, generation, outcome, sink);
    }

    /// The lookup ended: ignores superseded generations; otherwise evaluates the
    /// pin (failing closed on lookup failure when a pin is active), sends the
    /// answer to the sink, then wakes everyone waiting.
    pub(crate) fn end(
        &mut self,
        stack: &mut Stack,
        generation: u64,
        outcome: LookupOutcome,
        sink: Option<&LocatedSink>,
    ) {
        if generation != self.generation || self.waiting.is_none() {
            return;
        }
        let location: Location = match outcome {
            Ok(verified) => {
                let located = verified.located.clone();
                stack.observe_location_from(verified, self.networks);
                Ok(located)
            }
            Err(nf) => {
                stack.observe_location_failed(&nf);
                Err(nf)
            }
        };
        if let Some(s) = sink {
            s(&location);
        }
        for d in self.waiting.take().unwrap_or_default() {
            let _ = d.send(());
        }
    }
}

async fn run_stream_lookup(
    exit: &Exit,
    entry: &EntryRuntime,
    echo: &Echo,
    verify: bool,
    #[cfg(feature = "test-peer")] test_tls: Option<Arc<rustls::ClientConfig>>,
) -> LookupOutcome {
    let providers = if *echo == ECHO {
        PROVIDERS
    } else {
        std::slice::from_ref(echo)
    };
    #[cfg(feature = "test-peer")]
    if let Some(tls) = test_tls {
        return if verify {
            locate::verify_via(exit, entry, providers, tls, PROVIDER_TIMEOUT).await
        } else {
            locate::through_providers_via(exit, entry, providers, tls, PROVIDER_TIMEOUT)
                .await
                .map(single_verified)
        };
    }
    if verify {
        locate::verify_default_via(exit, entry, providers).await
    } else {
        locate::through_via(exit, entry, echo).await.map(single_verified)
    }
}

pub(crate) fn single_verified(located: locate::Located) -> Verified {
    Verified {
        observations: vec![located.clone()],
        located,
        cross_checked: false,
    }
}

/// Probes `entry -> exit` on a task of its own; what it finds comes back on `found`
/// with `done`, which a check without a probe hears at once.
pub(crate) fn probe(
    exit: Arc<Exit>,
    entry: Arc<EntryRuntime>,
    when: Probe,
    done: Option<Done>,
    found: &mpsc::UnboundedSender<Found>,
) {
    let found = found.clone();
    tokio::spawn(async move {
        match exit.probe_via(&entry).await {
            Some(reached) => {
                let _ = found.send((when, reached, done));
            }
            None => {
                if let Some(d) = done {
                    let _ = d.send(());
                }
            }
        }
    });
}

#[cfg(test)]
#[path = "controls_tests.rs"]
mod tests;
