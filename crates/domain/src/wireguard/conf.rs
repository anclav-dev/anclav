//! Reading a wg-quick configuration, strictly.

use std::net::IpAddr;

use super::{IGNORED_KEYS, Ipv4Net, MTU_RANGE, WgEndpoint, WgKey, WireGuard, WireGuardError};

fn parse_net(s: &str, what: &'static str) -> Result<Option<Ipv4Net>, WireGuardError> {
    let (addr, prefix) = s.trim().split_once('/').unwrap_or((s.trim(), ""));
    match addr
        .parse::<IpAddr>()
        .map_err(|_| WireGuardError::Address(what))?
    {
        IpAddr::V6(_) => Ok(None),
        IpAddr::V4(addr) => {
            let prefix = if prefix.is_empty() {
                32
            } else {
                prefix
                    .parse()
                    .ok()
                    .filter(|p| *p <= 32)
                    .ok_or(WireGuardError::Address(what))?
            };
            Ok(Some(Ipv4Net { addr, prefix }))
        }
    }
}

fn parse_endpoint(s: &str) -> Result<WgEndpoint, WireGuardError> {
    let s = s.trim();
    let (host, port) = if let Some(v6) = s.strip_prefix('[') {
        v6.split_once("]:").ok_or(WireGuardError::Endpoint)?
    } else {
        s.rsplit_once(':').ok_or(WireGuardError::Endpoint)?
    };
    let port: u16 = port.parse().map_err(|_| WireGuardError::Endpoint)?;
    let host_ok = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    if !host_ok || port == 0 {
        return Err(WireGuardError::Endpoint);
    }
    Ok(WgEndpoint {
        host: host.to_ascii_lowercase(),
        port,
    })
}

#[derive(Default)]
struct Raw {
    private_key: Option<String>,
    address: Option<String>,
    dns: Option<String>,
    mtu: Option<String>,
    public_key: Option<String>,
    preshared_key: Option<String>,
    endpoint: Option<String>,
    allowed_ips: Option<String>,
    keepalive: Option<String>,
}

fn set(slot: &mut Option<String>, value: &str, name: &'static str) -> Result<(), WireGuardError> {
    if slot.replace(value.trim().to_owned()).is_some() {
        return Err(WireGuardError::Twice(name));
    }
    Ok(())
}

impl WireGuard {
    /// Reads a wg-quick configuration.
    pub fn from_conf(text: &str) -> Result<Self, WireGuardError> {
        let mut raw = Raw::default();
        let mut section = None;
        let mut peers = 0;
        for (i, line) in text.lines().enumerate() {
            let n = i + 1;
            let line = line.split(['#', ';']).next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let name = name.trim().to_ascii_lowercase();
                if name == "peer" {
                    peers += 1;
                    if peers > 1 {
                        return Err(WireGuardError::ManyPeers);
                    }
                }
                if name != "peer" && name != "interface" {
                    return Err(WireGuardError::Line(n));
                }
                section = Some(name);
                continue;
            }
            let (key, value) = line.split_once('=').ok_or(WireGuardError::Line(n))?;
            let key = key.trim().to_ascii_lowercase();
            let Some(sec) = section.as_deref() else {
                return Err(WireGuardError::NoSection(n, key));
            };
            match (sec, key.as_str()) {
                ("interface", "privatekey") => set(&mut raw.private_key, value, "PrivateKey")?,
                ("interface", "address") => set(&mut raw.address, value, "Address")?,
                ("interface", "dns") => set(&mut raw.dns, value, "DNS")?,
                ("interface", "mtu") => set(&mut raw.mtu, value, "MTU")?,
                ("peer", "publickey") => set(&mut raw.public_key, value, "PublicKey")?,
                ("peer", "presharedkey") => set(&mut raw.preshared_key, value, "PresharedKey")?,
                ("peer", "endpoint") => set(&mut raw.endpoint, value, "Endpoint")?,
                ("peer", "allowedips") => set(&mut raw.allowed_ips, value, "AllowedIPs")?,
                ("peer", "persistentkeepalive") => set(&mut raw.keepalive, value, "PersistentKeepalive")?,
                (_, k) if IGNORED_KEYS.contains(&k) => {}
                _ => return Err(WireGuardError::UnknownKey(n, key)),
            }
        }
        Self::from_raw(raw)
    }

    fn from_raw(raw: Raw) -> Result<Self, WireGuardError> {
        let key = |v: Option<String>, what: &'static str| {
            WgKey::parse(&v.ok_or(WireGuardError::Missing(what))?).ok_or(WireGuardError::Key(what))
        };
        let list = |v: &Option<String>| -> Vec<String> {
            v.as_deref()
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect()
        };
        let mut v4 = Vec::new();
        for a in list(&raw.address) {
            v4.extend(parse_net(&a, "Address")?);
        }
        let address = *v4.first().ok_or(if raw.address.is_none() {
            WireGuardError::Missing("Address")
        } else {
            WireGuardError::NoIpv4("Address")
        })?;
        let mut allowed_ips = Vec::new();
        for a in list(&raw.allowed_ips) {
            allowed_ips.extend(parse_net(&a, "AllowedIPs")?);
        }
        if allowed_ips.is_empty() {
            return Err(if raw.allowed_ips.is_none() {
                WireGuardError::Missing("AllowedIPs")
            } else {
                WireGuardError::NoIpv4("AllowedIPs")
            });
        }
        // wg-quick also takes search domains in DNS; only addresses matter here.
        let dns = list(&raw.dns)
            .iter()
            .filter_map(|d| d.parse::<IpAddr>().ok())
            .filter_map(|ip| match ip {
                IpAddr::V4(v4) => Some(v4),
                IpAddr::V6(_) => None,
            })
            .collect();
        let mtu = raw
            .mtu
            .map(|m| {
                m.parse()
                    .ok()
                    .filter(|m| MTU_RANGE.contains(m))
                    .ok_or(WireGuardError::Number("MTU"))
            })
            .transpose()?;
        let keepalive_s = raw
            .keepalive
            .map(|k| {
                k.parse()
                    .map_err(|_| WireGuardError::Number("PersistentKeepalive"))
            })
            .transpose()?
            .filter(|k| *k != 0);
        Ok(Self {
            private_key: key(raw.private_key, "PrivateKey")?,
            address,
            dns,
            mtu,
            peer_public_key: key(raw.public_key, "PublicKey")?,
            preshared_key: raw
                .preshared_key
                .map(|k| WgKey::parse(&k).ok_or(WireGuardError::Key("PresharedKey")))
                .transpose()?,
            endpoint: parse_endpoint(&raw.endpoint.ok_or(WireGuardError::Missing("Endpoint"))?)?,
            allowed_ips,
            keepalive_s,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

    fn conf(extra_peer: &str) -> String {
        format!(
            "# from the provider\n[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32, fd00::2/128\n\
             DNS = 10.66.0.1, fd00::1, corp.example\nMTU = 1380\nPostUp = iptables ...\n\n\
             [Peer]\nPublicKey = {PUBLIC}\nEndpoint = vpn.example.com:51820\n\
             AllowedIPs = 0.0.0.0/0, ::/0\nPersistentKeepalive = 25\n{extra_peer}"
        )
    }

    #[test]
    fn a_provider_config_is_read() {
        let wg = WireGuard::from_conf(&conf("")).unwrap();
        assert_eq!(wg.private_key.to_string(), PRIVATE);
        assert_eq!(wg.peer_public_key.to_string(), PUBLIC);
        assert_eq!(
            wg.address,
            Ipv4Net {
                addr: Ipv4Addr::new(10, 66, 0, 2),
                prefix: 32
            }
        );
        assert_eq!(wg.dns, [Ipv4Addr::new(10, 66, 0, 1)]);
        assert_eq!((wg.mtu(), wg.keepalive_s), (1380, Some(25)));
        assert_eq!(wg.endpoint.to_string(), "vpn.example.com:51820");
        assert_eq!(
            wg.allowed_ips,
            [Ipv4Net {
                addr: Ipv4Addr::UNSPECIFIED,
                prefix: 0
            }]
        );
    }

    #[test]
    fn show_and_debug_never_print_the_private_key() {
        let wg = WireGuard::from_conf(&conf("")).unwrap();
        for text in [wg.to_string(), format!("{wg:?}")] {
            assert!(!text.contains(PRIVATE), "{text}");
            assert!(text.contains("vpn.example.com:51820"), "{text}");
        }
    }

    #[test]
    fn bad_configs_are_refused_with_a_reason() {
        let two = WireGuard::from_conf(&conf(&format!("[Peer]\nPublicKey = {PUBLIC}\n")));
        assert_eq!(two, Err(WireGuardError::ManyPeers));
        let v6 = conf("").replace("0.0.0.0/0, ::/0", "::/0");
        assert_eq!(
            WireGuard::from_conf(&v6),
            Err(WireGuardError::NoIpv4("AllowedIPs"))
        );
        let bad_key = conf("").replace(PUBLIC, "not-a-key");
        assert_eq!(
            WireGuard::from_conf(&bad_key),
            Err(WireGuardError::Key("PublicKey"))
        );
        let unknown = conf("Colour = blue\n");
        assert!(matches!(
            WireGuard::from_conf(&unknown),
            Err(WireGuardError::UnknownKey(_, _))
        ));
        let no_endpoint = conf("").replace("Endpoint = vpn.example.com:51820\n", "");
        assert_eq!(
            WireGuard::from_conf(&no_endpoint),
            Err(WireGuardError::Missing("Endpoint"))
        );
        let mtu = conf("").replace("MTU = 1380", "MTU = 9000");
        assert_eq!(WireGuard::from_conf(&mtu), Err(WireGuardError::Number("MTU")));
    }

    #[test]
    fn amneziawg_extension_keys_report_field_name_without_leaking_values() {
        let secret = "amnezia-header-protection-secret-value-9911";
        let with_jc = conf("").replace(
            "MTU = 1380\n",
            &format!(
                "MTU = 1380\nJc = 4\nJmin = 40\nJmax = 70\nS1 = 12\nS2 = 24\nS3 = 36\nS4 = 48\n\
                 H1 = 100\nH2 = 200\nH3 = 300\nH4 = 400\nI1 = <b 0xdeadbeef>\n\
                 HeaderProtectionKey = {secret}\n"
            ),
        );
        let err = WireGuard::from_conf(&with_jc).unwrap_err();
        assert!(matches!(err, WireGuardError::UnknownKey(_, ref k) if k == "jc"), "{err:?}");
        let msg = err.to_string();
        assert!(msg.contains("jc"), "{msg}");
        assert!(!msg.contains(secret), "{msg}");

        let with_hpk_first = conf("").replace(
            "MTU = 1380\n",
            &format!("MTU = 1380\nHeaderProtectionKey = {secret}\nS3 = 36\n"),
        );
        let err_hpk = WireGuard::from_conf(&with_hpk_first).unwrap_err();
        assert!(
            matches!(err_hpk, WireGuardError::UnknownKey(_, ref k) if k == "headerprotectionkey"),
            "{err_hpk:?}"
        );
        for text in [err_hpk.to_string(), format!("{err_hpk:?}")] {
            assert!(text.contains("headerprotectionkey"), "{text}");
            assert!(!text.contains(secret), "secret value leaked into error: {text}");
        }
    }
}
