//! `anclav browser-set <id> …`: the profile's browser installed or removed (ADR
//! 0018, from the machine's next start) and its settings (ADR 0013), each «auto»
//! or a value, through the same use cases as the app; applied when the browser
//! next starts. What is unusual is told after the change.

use anclav_app::{BrowserService, MachineRuntime};
use anclav_domain::{
    BrowserChange, BrowserOs, BrowserTheme, BrowserUrl, FontGroups, GeoPoint, LanguageTag, Languages, Media,
    NoisePreset, ProfileId, Setting, Timezone, Voices, WebRtc,
};
use anyhow::{Result, bail};

use crate::ctx::Ctx;

#[derive(clap::Args, Debug)]
pub struct BrowserSetArgs {
    id: String,
    /// The system the browser claims: linux, windows, macos, or auto (Linux,
    /// what the machine is). Windows and macOS read the fonts taken with
    /// `anclav browser fonts`; what they draw with WebGL shows they are not.
    #[arg(long, value_parser = parse_os)]
    os: Option<Setting<BrowserOs>>,
    /// The screen, one of the common sizes of its system (e.g. 1920x1080).
    #[arg(long, value_parser = parse_screen)]
    screen: Option<(u16, u16)>,
    /// Languages in order (de-DE,de,en), or auto (the machine's).
    #[arg(long, value_parser = parse_languages)]
    languages: Option<Setting<Languages>>,
    /// A time zone (Europe/Berlin), or auto (the machine's).
    #[arg(long, value_parser = auto(|s| Timezone::try_from(s).map_err(|e| e.to_string())))]
    timezone: Option<Setting<Timezone>>,
    /// A position as LAT,LON, or auto (derived from exit country when enabled).
    #[arg(long, value_parser = parse_position)]
    geolocation: Option<Setting<GeoPoint>>,
    /// Auto-derive geolocation from exit country with Ask permission: on or off.
    #[arg(long, value_parser = parse_on)]
    auto_geo: Option<bool>,
    /// auto (exit public IP) or off.
    #[arg(long, value_parser = parse_webrtc)]
    webrtc: Option<WebRtc>,
    /// Noise preset for canvas, audio and text: standard or off (honest Linux).
    #[arg(long, value_parser = parse_noise)]
    noise: Option<NoisePreset>,
    /// The persona's own canvas image: on or off.
    #[arg(long, value_parser = parse_on)]
    canvas: Option<bool>,
    /// The persona's own audio: on or off.
    #[arg(long, value_parser = parse_on)]
    audio: Option<bool>,
    /// The persona's own text metrics: on or off.
    #[arg(long, value_parser = parse_on)]
    text: Option<bool>,
    /// Font groups a machine of its system installs (libreoffice,web), none, or auto (drawn).
    #[arg(long, value_parser = parse_fonts)]
    fonts: Option<Setting<FontGroups>>,
    /// Cores the browser shows (no more than the machine's), or auto.
    #[arg(long, value_parser = auto(|s| s.parse::<u8>().map_err(|e| e.to_string())))]
    cores: Option<Setting<u8>>,
    /// Microphones, cameras and speakers as M,C,S, or auto (one sound card).
    #[arg(long, value_parser = parse_media)]
    media: Option<Setting<Media>>,
    /// speech-dispatcher, or auto (none).
    #[arg(long, value_parser = parse_voices)]
    voices: Option<Setting<Voices>>,
    /// Do Not Track and Global Privacy Control: on or off.
    #[arg(long, value_parser = parse_on)]
    dnt: Option<bool>,
    /// Pages opened at a start, comma-separated, or none.
    #[arg(long, value_parser = parse_pages)]
    start_pages: Option<Vec<BrowserUrl>>,
    /// Open the last session's tabs at a start: on or off.
    #[arg(long, value_parser = parse_on)]
    restore_session: Option<bool>,
    /// The browser's look, its frame and what pages are told: dark or light.
    #[arg(long, value_parser = parse_theme)]
    theme: Option<BrowserTheme>,
    /// Bundled uBlock Origin extension: on or off (default off).
    #[arg(long, value_parser = parse_on)]
    ublock: Option<bool>,
    /// Allow AI agents (MCP/CLI) to inspect and control the running browser: on or off (default off).
    #[arg(long, value_parser = parse_on)]
    agent_control: Option<bool>,
    /// Reset browser identity to Auto and align device timezone/locale with the exit.
    #[arg(long)]
    match_device: bool,
    /// A new fingerprint: another screen, window and seed (fonts, noise, device
    /// names), every choice kept. Applies at the next browser start.
    #[arg(long)]
    new: bool,
    #[command(flatten)]
    install: InstallArgs,
}

/// The browser installed or removed (ADR 0018).
#[derive(clap::Args, Debug)]
struct InstallArgs {
    /// Install the browser: the machine has it from its next start.
    #[arg(long, conflicts_with = "disable")]
    enable: bool,
    /// Remove the browser: the machine is without it from its next start. Its
    /// data in the machine is kept unless --delete-data.
    #[arg(long)]
    disable: bool,
    /// With --disable: delete the browser's data in the machine (sign-ins,
    /// cookies, history); now if it runs, else at its next start.
    #[arg(long, requires = "disable")]
    delete_data: bool,
}

impl InstallArgs {
    /// Whether the browser is to be on, if asked.
    fn wanted(&self) -> Option<bool> {
        (self.enable || self.disable).then_some(self.enable)
    }
}

type Parse<T> = fn(&str) -> Result<T, String>;

/// «auto», or a value `parse` reads.
fn auto<T: Clone + Send + Sync + 'static>(
    parse: Parse<T>,
) -> impl Fn(&str) -> Result<Setting<T>, String> + Clone {
    move |s| {
        if s == "auto" {
            Ok(Setting::Auto)
        } else {
            parse(s).map(Setting::Custom)
        }
    }
}

/// `WIDTHxHEIGHT`; whether its system has it is checked as it is set.
pub fn parse_screen(s: &str) -> Result<(u16, u16), String> {
    let wrong = || "WIDTHxHEIGHT, e.g. 1920x1080".to_owned();
    let (w, h) = s.split_once('x').ok_or_else(wrong)?;
    Ok((w.parse().map_err(|_| wrong())?, h.parse().map_err(|_| wrong())?))
}

fn parse_os(s: &str) -> Result<Setting<BrowserOs>, String> {
    auto(|s| {
        BrowserOs::ALL
            .into_iter()
            .find(|o| o.name() == s)
            .ok_or_else(|| "auto, linux, windows or macos".into())
    })(s)
}

fn parse_languages(s: &str) -> Result<Setting<Languages>, String> {
    auto(|s| {
        let tags = s
            .split(',')
            .map(|t| LanguageTag::try_from(t.trim().to_owned()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Languages::try_from(tags).map_err(|e| e.to_string())
    })(s)
}

fn parse_position(s: &str) -> Result<Setting<GeoPoint>, String> {
    auto(|s| {
        let (lat, lon) = s.split_once(',').ok_or("LAT,LON")?;
        let num = |v: &str| v.trim().parse::<f64>().map_err(|e| e.to_string());
        GeoPoint::new(num(lat)?, num(lon)?).map_err(|e| e.to_string())
    })(s)
}

fn parse_webrtc(s: &str) -> Result<WebRtc, String> {
    match s {
        "auto" => Ok(WebRtc::Auto),
        "off" => Ok(WebRtc::Off),
        _ => Err("auto or off".into()),
    }
}

fn parse_noise(s: &str) -> Result<NoisePreset, String> {
    match s {
        "standard" => Ok(NoisePreset::Standard),
        "off" => Ok(NoisePreset::Off),
        _ => Err("standard or off".into()),
    }
}

fn parse_on(s: &str) -> Result<bool, String> {
    match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("on or off".into()),
    }
}

fn parse_fonts(s: &str) -> Result<Setting<FontGroups>, String> {
    auto(|s| {
        let ids: Vec<String> = if s == "none" {
            Vec::new()
        } else {
            s.split(',').map(|g| g.trim().to_owned()).collect()
        };
        FontGroups::try_from(ids).map_err(|e| {
            let mut all: Vec<&str> = BrowserOs::ALL.into_iter().flat_map(FontGroups::of).collect();
            all.sort_unstable();
            all.dedup();
            format!("{e}: {}", all.join(", "))
        })
    })(s)
}

fn parse_media(s: &str) -> Result<Setting<Media>, String> {
    auto(|s| {
        let n: Vec<u8> = s
            .split(',')
            .map(|n| n.trim().parse::<u8>().map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        let [mics, cams, speakers] = n.as_slice() else {
            return Err("MICROPHONES,CAMERAS,SPEAKERS".into());
        };
        Media::new(*mics, *cams, *speakers).map_err(|e| e.to_string())
    })(s)
}

fn parse_voices(s: &str) -> Result<Setting<Voices>, String> {
    auto(|s| match s {
        "speech-dispatcher" => Ok(Voices::SpeechDispatcher),
        _ => Err("auto or speech-dispatcher".into()),
    })(s)
}

fn parse_theme(s: &str) -> Result<BrowserTheme, String> {
    match s {
        "dark" => Ok(BrowserTheme::Dark),
        "light" => Ok(BrowserTheme::Light),
        _ => Err("dark or light".into()),
    }
}

fn parse_pages(s: &str) -> Result<Vec<BrowserUrl>, String> {
    if s == "none" {
        return Ok(Vec::new());
    }
    s.split(',')
        .map(|u| BrowserUrl::try_from(u.trim().to_owned()).map_err(|e| e.to_string()))
        .collect()
}

impl BrowserSetArgs {
    fn changes(self) -> Vec<BrowserChange> {
        let mut c = Vec::new();
        let mut put = |v: Option<BrowserChange>| c.extend(v);
        // The system first: the screens, pairs and groups chosen are its.
        put(self.os.map(BrowserChange::Os));
        put(self.screen.map(BrowserChange::Screen));
        put(self.languages.map(BrowserChange::Languages));
        put(self.timezone.map(BrowserChange::Timezone));
        put(self.geolocation.map(BrowserChange::Geolocation));
        put(self.auto_geo.map(BrowserChange::AutoGeo));
        put(self.webrtc.map(BrowserChange::WebRtc));
        put(self.noise.map(BrowserChange::NoisePreset));
        put(self.canvas.map(BrowserChange::Canvas));
        put(self.audio.map(BrowserChange::Audio));
        put(self.text.map(BrowserChange::Text));
        put(self.fonts.map(BrowserChange::Fonts));
        put(self.cores.map(BrowserChange::Cores));
        put(self.media.map(BrowserChange::Media));
        put(self.voices.map(BrowserChange::Voices));
        put(self.dnt.map(BrowserChange::Dnt));
        put(self.start_pages.map(BrowserChange::StartPages));
        put(self.restore_session.map(BrowserChange::RestoreSession));
        put(self.theme.map(BrowserChange::Theme));
        put(self.ublock.map(BrowserChange::Ublock));
        put(self.agent_control.map(BrowserChange::AgentControl));
        c
    }
}

pub fn run(ctx: &Ctx, a: BrowserSetArgs) -> Result<()> {
    let id = ProfileId::try_from(a.id.as_str())?;
    let svc = BrowserService::new(&ctx.profiles, &ctx.runtime, &ctx.images);
    let renew = a.new;
    let match_device = a.match_device;
    let install = a.install.wanted();
    let delete_data = a.install.delete_data;
    let changes = a.changes();
    if changes.is_empty() && !renew && !match_device && install.is_none() {
        bail!("nothing to change: see `anclav browser-set --help`");
    }
    let mut rng = rand::rng();
    let mut profile = None;
    if let Some(on) = install {
        let p = svc.set_installed(&id, on, delete_data)?;
        let machines = ctx.machines();
        if machines.since_boot(&p, &machines.status(&id)?)?.components {
            let change = if on { "get" } else { "drop" };
            println!("the machine runs as it started: restart it to {change} the browser");
        }
        profile = Some(p);
    }
    if match_device {
        profile = Some(svc.match_device(&id, true, &mut rng)?);
    }
    // The new fingerprint first: a value given with it is kept.
    if renew {
        profile = Some(svc.new_fingerprint(&id, &mut rng)?);
    }
    for change in changes {
        profile = Some(svc.change(&id, change, &mut rng)?);
    }
    let exit = ctx.runtime.exit_address(&id, false).ok().flatten();
    if let Some(p) = profile.and_then(|p| {
        p.browser
            .map(|b| b.resolve(&p.device, &p.resources, exit.as_ref()))
    }) {
        for f in &p.findings {
            println!("WARNING: {:?}: {:?}", f.setting, f.finding);
        }
    }
    if svc.changed_since_start(&id)? {
        println!("the browser runs with the settings it started with: close it and open it again");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_parse_as_written_and_auto_is_auto() {
        assert_eq!(parse_screen("1440x900"), Ok((1440, 900)));
        assert!(parse_screen("1440").unwrap_err().contains("1920x1080"));
        assert_eq!(parse_os("macos"), Ok(Setting::Custom(BrowserOs::MacOs)));
        assert_eq!(parse_os("auto"), Ok(Setting::Auto));
        assert!(parse_os("ios").is_err());
        assert_eq!(parse_webrtc("off"), Ok(WebRtc::Off));
        assert!(matches!(parse_languages("auto"), Ok(Setting::Auto)));
        assert!(matches!(parse_languages("de-DE,de"), Ok(Setting::Custom(_))));
        assert!(parse_languages("xx").is_err());
        assert!(matches!(parse_position("52.52, 13.40"), Ok(Setting::Custom(_))));
        assert!(parse_position("100,0").is_err());
        assert!(matches!(parse_media("1,0,1"), Ok(Setting::Custom(_))));
        assert!(parse_media("1,0").is_err());
        assert!(matches!(parse_fonts("none"), Ok(Setting::Custom(_))));
        assert!(parse_fonts("windows").unwrap_err().contains("libreoffice"));
        assert_eq!(parse_pages("none"), Ok(Vec::new()));
        assert!(parse_pages("file:///x").is_err());
    }
}
