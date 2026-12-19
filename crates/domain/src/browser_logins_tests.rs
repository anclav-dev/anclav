use super::*;
use crate::crypto::des3_ede_cbc_encrypt;

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    if content.len() < 128 {
        out.push(u8::try_from(content.len()).unwrap());
    } else {
        out.push(0x81);
        out.push(u8::try_from(content.len()).unwrap());
    }
    out.extend_from_slice(content);
    out
}

#[test]
fn decrypts_sdr_encrypted_username_and_password_fields() {
    let master_key = *b"0123456789abcdefABCDEFGH";
    let iv = *b"iv123456";
    let ct = des3_ede_cbc_encrypt(&master_key, iv, b"s3cr3t-browser-pw");
    let alg = der_tlv(
        TAG_SEQUENCE,
        &[der_tlv(TAG_OID, OID_DES_EDE3_CBC), der_tlv(TAG_OCTET_STRING, &iv)].concat(),
    );
    let der = der_tlv(
        TAG_SEQUENCE,
        &[
            der_tlv(TAG_OCTET_STRING, &CKA_ID),
            alg,
            der_tlv(TAG_OCTET_STRING, &ct),
        ]
        .concat(),
    );
    let b64 = BASE64.encode(&der);
    crate::fixtures_out::save("sdr-field.b64", b64.as_bytes());
    let plain = decrypt_sdr_field(&b64, &master_key).unwrap();
    assert_eq!(plain.as_str(), "s3cr3t-browser-pw");
}

#[test]
fn empty_or_invalid_logins_json_returns_empty_and_bad_key4_reports_protected() {
    assert_eq!(
        decode_browser_logins(br#"{"logins":[]}"#, b""),
        BrowserLoginsOutcome::Ready(Vec::new())
    );
    let with_entry = br#"{"logins":[{"guid":"g1","hostname":"https://example.com","encryptedUsername":"AA==","encryptedPassword":"AA=="}]}"#;
    assert_eq!(
        decode_browser_logins(with_entry, b"not-a-valid-key4"),
        BrowserLoginsOutcome::PrimaryPasswordProtected
    );
}

#[test]
fn parse_der_u32_rejects_overflowing_five_byte_and_negative_integers() {
    assert_eq!(parse_der_u32(&[0x01, 0x00, 0x00, 0x00, 0x01]), None);
    assert_eq!(parse_der_u32(&[0x00, 0x80, 0x00, 0x00, 0x01]), Some(0x8000_0001));
    assert_eq!(parse_der_u32(&[0x00, 0xff, 0xff, 0xff, 0xff]), Some(u32::MAX));
    assert_eq!(parse_der_u32(&[0x80]), None);
    assert_eq!(parse_der_u32(&[]), None);
}
