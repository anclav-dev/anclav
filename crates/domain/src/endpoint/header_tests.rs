use super::*;
use crate::harness::{Credential, Harness, Install, install_plan};

fn make_endpoint(name: &str, kind: EndpointKind, raw_url: &str, models: &[&str]) -> Endpoint {
    Endpoint::new(
        EndpointName::try_from(name.to_owned()).unwrap(),
        kind,
        EndpointUrl::try_from(raw_url.to_owned()).unwrap(),
        models
            .iter()
            .map(|m| ModelId::try_from((*m).to_owned()).unwrap())
            .collect(),
    )
    .unwrap()
}

#[test]
fn rejects_credential_and_http_framing_headers_case_insensitively() {
    for forbidden in [
        "Authorization",
        "authorization",
        "Proxy-Authorization",
        "Cookie",
        "X-API-Key",
        "x-api-key",
        "X-Goog-Api-Key",
        "Api-Key",
        "X-Auth-Token",
        "Host",
        "Content-Length",
        "Transfer-Encoding",
        "Connection",
        "Upgrade",
        "TE",
        "Proxy-Connection",
        "Keep-Alive",
    ] {
        assert!(
            matches!(
                EndpointHeader::new(forbidden, "some-value"),
                Err(EndpointError::BadHeader(_))
            ),
            "expected {forbidden} to be rejected"
        );
    }
    assert!(EndpointHeader::new("X-Gateway-Tenant", "team-alpha").is_ok());
}

#[test]
fn enforces_combined_header_byte_cap_and_round_trips_max_install_plan() {
    // 5 headers of 100 bytes each + separators ("Name: val" = 100, 4 * ", " = 8 => 508 <= 512).
    let val = "v".repeat(90);
    let fit: Vec<EndpointHeader> = (0..5)
        .map(|i| EndpointHeader::new(&format!("X-Hdr-0{i}"), &val).unwrap())
        .collect();
    let ep = make_endpoint(
        "gw-max",
        EndpointKind::Anthropic,
        "https://gw.example.com/anthropic",
        &["claude-sonnet-4-6"],
    )
    .with_headers(fit)
    .unwrap();
    let plan = install_plan(Harness::ClaudeCode, Credential::Key, Some(&ep)).unwrap();
    let wire = serde_json::to_string(&plan).unwrap();
    let decoded: Vec<Install> = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded, plan);
    let launcher = decoded[0].launcher("/opt/harness/claude-code/1/claude").unwrap();
    assert!(launcher.contains("export ANTHROPIC_CUSTOM_HEADERS='X-Hdr-00:"));

    // Adding one more header pushes combined serialized length past 512 bytes and is rejected.
    let too_big: Vec<EndpointHeader> = (0..6)
        .map(|i| EndpointHeader::new(&format!("X-Hdr-0{i}"), &val).unwrap())
        .collect();
    assert_eq!(
        make_endpoint(
            "gw-over",
            EndpointKind::Anthropic,
            "https://gw.example.com/anthropic",
            &[],
        )
        .with_headers(too_big),
        Err(EndpointError::TooManyHeaders)
    );
}
