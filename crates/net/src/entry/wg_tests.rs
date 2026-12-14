use super::*;

#[test]
fn adaptive_tick_slows_when_tunnel_is_quiet_and_speeds_up_on_work_or_handshake() {
    assert_eq!(tick_interval(&TunnelState::Up, false), IDLE_TICK);
    assert_eq!(tick_interval(&TunnelState::Idle, false), IDLE_TICK);
    assert_eq!(tick_interval(&TunnelState::Up, true), ACTIVE_TICK);
    assert_eq!(tick_interval(&TunnelState::Idle, true), ACTIVE_TICK);
    assert_eq!(tick_interval(&TunnelState::Connecting, false), ACTIVE_TICK);
    assert_eq!(
        tick_interval(
            &TunnelState::Down {
                why: Why::NoAnswer,
                text: "down".into()
            },
            false
        ),
        ACTIVE_TICK
    );
}
