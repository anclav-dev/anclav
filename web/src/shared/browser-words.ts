/* The browser settings' words (ADR 0013): a finding's short reason, the
   names of the font groups, why a value or a cookie file was refused. */
import type { BrowserFinding, FontStatus } from './browser-types'
import { t } from './i18n'

/** The one line a row shows beside its dot (or under its field, refused). */
export function findingWords(f: BrowserFinding): string {
  switch (f.code) {
    case 'claimedSystem': return f.os === 'windows'
      ? t('Shows in WebGL images, drawn in software, and in the CPU: arm64, not x86')
      : t('Shows in WebGL images: they are drawn in software')
    case 'otherSystem': return t('Of another system: «Auto» is used')
    case 'coresAboveMachine': return t('More than the machine has ({machine})', { machine: f.machine })
    case 'coresUncommon': return t('Few computers have {cores} cores', { cores: f.cores })
    case 'languageZone': return t('No language of the time zone’s country ({country})', { country: f.country })
    case 'geoZone': return t('In another country ({country}) than the time zone', { country: f.country })
    case 'webRtcOff': return t('Few browsers are without WebRTC')
    case 'noiseOff': return t('Off: every profile shows the same')
  }
}

/** A font group a machine of the claimed system installs, by its id. */
export function fontGroupName(id: string): string {
  switch (id) {
    case 'libreoffice': return 'LibreOffice'
    case 'distro-i18n': return t('Languages of the distribution')
    case 'meslo': return 'Meslo'
    case 'dev': return t('For programming')
    case 'web': return t('Web fonts')
    case 'office': return 'Microsoft Office'
    case 'pan-euro': return t('Office’s European fonts')
    case 'cascadia': return 'Cascadia'
    case 'hololens': return 'HoloLens MDL2'
    case 'apple-optional': return t('Downloaded by macOS')
    default: return id
  }
}

/** What the person's fonts of a system hold, in one line. */
export function fontStatusWords(s: FontStatus): string {
  if (!s.taken) return t('Not taken yet: sites see too few of its fonts')
  if (s.missing.length === 0) return t('{n} families, every base one', { n: s.families })
  const shown = s.missing.slice(0, 3).join(', ')
  const more = s.missing.length - 3
  return more > 0
    ? t('{n} families; missing {shown} and {more} more', { n: s.families, shown, more })
    : t('{n} families; missing {shown}', { n: s.families, shown })
}

export function browserValueWords(what: string): string {
  switch (what) {
    case 'language': return t('Not a language the machine has, such as de-DE.')
    case 'position': return t('A position is a latitude within ±90 and a longitude within ±180, such as 52.52, 13.40.')
    case 'startPages': return t('At most 10 start pages, each an http or https address.')
    case 'media': return t('At most 4 devices of each kind.')
    default: return t('The browser cannot show this value.')
  }
}

export function cookieFileWords(why: string): string {
  switch (why) {
    case 'tooLarge': return t('The cookie file is larger than 8 MB.')
    case 'tooMany': return t('The file has more than 20 000 cookies.')
    default: return t('The file holds no cookies that can be read: a browser extension’s JSON or a cookies.txt.')
  }
}

export function browserAddonWords(why: string): string {
  switch (why) {
    case 'tooMany': return t('At most 20 extensions can be installed in one profile.')
    case 'tooLarge': return t('The extension package is larger than 50 MB.')
    case 'duplicate': return t('This extension is already installed.')
    case 'notFound': return t('This extension is not there any more.')
    case 'badManifest': return t('The extension package has no readable manifest.json.')
    case 'badSource': return t('Enter a Firefox Add-ons URL (addons.mozilla.org) or add-on slug.')
    case 'unsafeArchive': return t('The extension archive contains an unsafe path or symlink.')
    case 'hashMismatch': return t('The downloaded extension failed its checksum check.')
    default: return t('The extension could not be installed.')
  }
}
