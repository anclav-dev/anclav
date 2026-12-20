//! Native macOS trackpad scroll-wheel phase observer for 0 ms 2-finger swipe
//! navigation.
//!
//! `WKWebView`'s DOM `WheelEvent` does not expose `AppKit`'s `NSEvent.phase` or
//! `NSEvent.momentumPhase`. Installing a single local scroll-wheel event
//! monitor on the main thread lets us emit `"swipe-phase"` to the `main`
//! window strictly on gesture transitions (`"began"`, `"ended"`,
//! `"cancelled"`, `"momentum"`) with zero IPC overhead during active scroll
//! frames and without modifying or swallowing any event.
#![cfg_attr(target_os = "macos", allow(unsafe_code))]

use crate::AppHandle;

/// Event emitted to [`crate::window::MAIN`] on macOS trackpad scroll phase
/// transitions (`"began"`, `"ended"`, `"cancelled"`, `"momentum"`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const SWIPE_PHASE_EVENT: &str = "swipe-phase";

/// Installs the native scroll-wheel phase observer on the main thread.
/// No-op on non-macOS platforms.
pub fn install(app: &AppHandle) {
    imp::install(app);
}

/// Removes the native scroll-wheel phase observer on app exit.
/// No-op on non-macOS platforms.
pub fn uninstall() {
    imp::uninstall();
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use crate::AppHandle;

    pub fn install(_app: &AppHandle) {}

    pub fn uninstall() {}
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventPhase};
    use tauri::{Emitter, Manager};
    use crate::AppHandle;

    use super::SWIPE_PHASE_EVENT;

    const PHASE_BEGAN: &str = "began";
    const PHASE_ENDED: &str = "ended";
    const PHASE_CANCELLED: &str = "cancelled";
    const PHASE_MOMENTUM: &str = "momentum";

    thread_local! {
        static MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    }

    /// Maps an `NSEvent`'s `phase` and `momentumPhase` onto an optional
    /// transition name to emit to the webview. Never emits on `Changed`,
    /// `Stationary`, `MayBegin`, or empty frames, and deduplicates
    /// `"momentum"` so it fires at most once per gesture.
    pub(super) fn classify_phase(
        phase: NSEventPhase,
        momentum: NSEventPhase,
        momentum_emitted: &mut bool,
    ) -> Option<&'static str> {
        if phase.contains(NSEventPhase::Began) && momentum.is_empty() {
            *momentum_emitted = false;
            return Some(PHASE_BEGAN);
        }
        if phase.contains(NSEventPhase::Ended) {
            return Some(PHASE_ENDED);
        }
        if phase.contains(NSEventPhase::Cancelled) {
            *momentum_emitted = false;
            return Some(PHASE_CANCELLED);
        }
        if momentum.contains(NSEventPhase::Began) {
            if !*momentum_emitted {
                *momentum_emitted = true;
                return Some(PHASE_MOMENTUM);
            }
            return None;
        }
        if momentum.contains(NSEventPhase::Ended) || momentum.contains(NSEventPhase::Cancelled) {
            *momentum_emitted = false;
        }
        None
    }

    pub fn install(app: &AppHandle) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        // Remove any prior monitor before installing a new one.
        uninstall();

        // Cache `main`'s NSWindow pointer address once at install time so the
        // 60–120 Hz scroll handler never borrows Tauri's `WindowsStore` RefCell
        // synchronously inside AppKit event dispatch.
        let Some(main_ns_win_addr) = app
            .get_webview_window(crate::window::MAIN)
            .and_then(|win| win.ns_window().ok())
            .map(<*mut std::ffi::c_void>::addr)
        else {
            return;
        };

        let handle = app.clone();
        let momentum_emitted = Cell::new(false);
        let block = RcBlock::new(move |event_ptr: NonNull<NSEvent>| -> *mut NSEvent {
            // Guard against any panic unwinding across the Objective-C FFI
            // boundary (workspace uses `panic = "unwind"` and `block2` uses
            // `extern "C-unwind"` without an unwind barrier).
            let _ = catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: AppKit invokes the local event monitor handler
                // synchronously on the main thread with a valid, non-null
                // NSEvent pointer live for the duration of this callback.
                let event = unsafe { event_ptr.as_ref() };
                // Fail closed when `event.window(mtm)` is `None`, and match
                // strictly against the cached `main` NSWindow address so
                // standalone `browser-*`, `terminal-*`, and `tray` windows
                // never emit swipe transitions to `main`.
                let targets_main = event
                    .window(mtm)
                    .is_some_and(|w| Retained::as_ptr(&w).addr() == main_ns_win_addr);
                if event.hasPreciseScrollingDeltas() && targets_main {
                    let mut emitted = momentum_emitted.get();
                    let next = classify_phase(event.phase(), event.momentumPhase(), &mut emitted);
                    momentum_emitted.set(emitted);
                    if let Some(phase) = next {
                        let _ = handle.emit_to(crate::window::MAIN, SWIPE_PHASE_EVENT, phase);
                    }
                }
            }));
            // Always return the original NSEvent pointer unmodified so no
            // scroll event is ever swallowed or altered.
            event_ptr.as_ptr()
        });

        // SAFETY: Called on the main thread (guarded by MainThreadMarker); the
        // handler catches all panics and always returns the original non-null
        // NSEvent pointer unmodified; the returned monitor handle is retained
        // on the main thread for the app's lifetime until `uninstall()`.
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::ScrollWheel, &block)
        };
        MONITOR.with(|slot| {
            *slot.borrow_mut() = monitor;
        });
    }

    pub fn uninstall() {
        if MainThreadMarker::new().is_none() {
            return;
        }
        let monitor = MONITOR.with(|slot| slot.borrow_mut().take());
        if let Some(monitor) = monitor {
            // SAFETY: Called on the main thread (guarded by MainThreadMarker)
            // with the monitor handle returned by
            // `addLocalMonitorForEventsMatchingMask_handler`.
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2_app_kit::NSEventPhase;

    use super::imp::classify_phase;

    #[test]
    fn emits_only_on_phase_transitions_and_deduplicates_momentum() {
        let mut momentum_emitted = false;
        let none = NSEventPhase::None;

        assert_eq!(
            classify_phase(NSEventPhase::MayBegin, none, &mut momentum_emitted),
            None
        );
        assert_eq!(
            classify_phase(NSEventPhase::Began, none, &mut momentum_emitted),
            Some("began")
        );
        assert_eq!(
            classify_phase(NSEventPhase::Changed, none, &mut momentum_emitted),
            None
        );
        assert_eq!(
            classify_phase(NSEventPhase::Stationary, none, &mut momentum_emitted),
            None
        );
        assert_eq!(
            classify_phase(NSEventPhase::Ended, none, &mut momentum_emitted),
            Some("ended")
        );
        assert_eq!(
            classify_phase(none, NSEventPhase::Began, &mut momentum_emitted),
            Some("momentum")
        );
        assert_eq!(
            classify_phase(none, NSEventPhase::Began, &mut momentum_emitted),
            None,
            "repeated momentum began is deduplicated"
        );
        assert_eq!(
            classify_phase(none, NSEventPhase::Changed, &mut momentum_emitted),
            None
        );
        assert_eq!(
            classify_phase(none, NSEventPhase::Ended, &mut momentum_emitted),
            None
        );
        assert!(!momentum_emitted);

        // Next gesture begins cleanly and can emit momentum again.
        assert_eq!(
            classify_phase(NSEventPhase::Began, none, &mut momentum_emitted),
            Some("began")
        );
        assert_eq!(
            classify_phase(NSEventPhase::Cancelled, none, &mut momentum_emitted),
            Some("cancelled")
        );
        assert_eq!(
            classify_phase(none, NSEventPhase::Began, &mut momentum_emitted),
            Some("momentum")
        );

        // A new began resets momentum deduplication even if momentum Ended was skipped.
        assert_eq!(
            classify_phase(NSEventPhase::Began, none, &mut momentum_emitted),
            Some("began")
        );
        assert!(!momentum_emitted);
        assert_eq!(
            classify_phase(NSEventPhase::Began, NSEventPhase::Began, &mut momentum_emitted),
            Some("momentum"),
            "began with non-empty momentum is not treated as a fresh finger touch"
        );
    }
}
