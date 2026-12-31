/* Core failures in plain user language (`apps/desktop/src/error.rs`). */
import type { CoreErrorCode, CoreErrorData, CoreErrorField, CoreErrorKind } from './api-types'
import { t } from './i18n'
import { desktopPlatform } from './lib/platform'
import { accountsErrorWords } from './account-error-words'
import { browserAddonWords, browserValueWords, cookieFileWords } from './browser-words'
import { bundleErrorWords } from './bundle-words'
import { fileWords } from './file-words'
import { endpointWords, variableWords } from './model-words'
import { exitDownWords } from './network-words'
import { externalAppErrorWords, profileMetaErrorWords } from './profile-words'
import { proxyLineWords } from './proxy-line-words'
import { storeErrorWords } from './secret-store-words'
import { projectFolderWords, projectPlaceWords, syncRefusedWords } from './sync-words'
import { serverErrorWords } from './server-words'
import { sizeWords } from './size-words'
import { snapshotErrorWords } from './snapshot-words'
import { sizeText } from './format'

/** A failed command: `kind` says what the page can do about it, `message` is
 *  the sentence to show. */
export class CoreError extends Error {
  readonly kind: CoreErrorKind
  readonly code: CoreErrorCode
  readonly params: Record<string, string>
  readonly field: CoreErrorField | null
  constructor(data: CoreErrorData) {
    const params = data.params ?? {}
    super(describe(data.code, params) || t('Something went wrong.'))
    this.kind = data.kind
    this.code = data.code
    this.params = params
    this.field = data.field ?? null
  }
}

/** The field a refused value was typed into, if the error is about one. */
export function errorField(error: unknown): CoreErrorField | null {
  return error instanceof CoreError ? error.field : null
}

/** What went wrong in the core's own words, for the app's log and «Copy
 *  details»: only failures nobody can act on carry it. */
export function errorDetail(error: unknown): string | null {
  return error instanceof CoreError ? (error.params.detail ?? null) : null
}

/** The sentence for a code, its values filled in. */
export function describe(code: CoreErrorCode, p: Record<string, string>): string {
  switch (code) {
    case 'failed': return t('Something went wrong.')
    case 'internal': return t('Something went wrong inside the app.')
    case 'profileNotFound': return t('This profile is not there any more.')
    case 'profileExists': return t('A profile named «{name}» exists already.', p)
    case 'nameEmpty': return t('Give the profile a name.')
    case 'nameTooLong': return t('A profile name is at most {max} characters.', p)
    case 'nameControl': return t('A profile name cannot hold line breaks or other control characters.')
    case 'hostname': return t('Up to 63 lowercase letters, digits and «-», not first or last.')
    case 'user': return t('Up to 32 lowercase letters, digits, «-» and «_», starting with a letter.')
    case 'reservedUser': return t('«{name}» is a system account: choose another name.', p)
    case 'timezone': return t('Not a time zone, such as Europe/Berlin or UTC.')
    case 'locale': return t('Not a language setting, such as en_US.UTF-8.')
    case 'cores': return t('Cores must be between 1 and {max}.', p)
    case 'memory': return t('Memory must be between {min} and {max}.', { min: sizeWords(Number(p.min)), max: sizeWords(Number(p.max)) })
    case 'disk': return t('The disk must be between {min} and {max}.', { min: sizeWords(Number(p.min)), max: sizeWords(Number(p.max)) })
    case 'diskShrink': return t('The disk is {have} and cannot shrink to {want}: what was written to it stays.', { have: sizeWords(Number(p.have)), want: sizeWords(Number(p.want)) })
    case 'unknownCpu': return t('This CPU model is not in the list.')
    case 'midr': return t('A Hardware ID is a 32-bit hex value whose architecture digit is f, such as 0x413fd0c1.')
    case 'midrApple': return t('Implementer 0x61 is Apple: the machine would show who made this computer.')
    case 'running': return t('The machine is running: stop it first.')
    case 'notRunning': return t('The machine is stopped: start it first.')
    case 'busy': return t('The machine is already starting or stopping.')
    case 'noImage': return t('There is no VM runtime yet: import one in Settings → Machines.')
    case 'imageOutdated': return t('The VM runtime was built for another version of anclav: import the new one in Settings → Machines.')
    case 'imageRelease': return imageReleaseWords(p.why ?? '', p)
    case 'machineOutdated': return t('The machine was started by an older version of anclav: it can do this once it starts again (on a server, once its server part is updated in Settings → Integrations → Remote servers).')
    case 'restartNeeded': return t('The machine takes this change only when it starts again. Nothing was changed.')
    case 'noBrowser': return t('This machine’s VM runtime has no Browser component: import the new VM runtime in Settings → Machines, then restart the machine.')
    case 'browserNotInstalled': return t('The browser is not installed in this profile: install it in its Browser tab.')
    case 'browserAfterRestart': return t('The machine started without the browser: restart it to use the browser.')
    case 'runnerMissing': return t('The part of anclav that runs machines is missing ({path}). Install anclav again.', p)
    case 'cliMissing': return t('A part of anclav that ssh needs is missing ({path}). Install anclav again.', p)
    case 'machineFailed': return t('The machine did not start.')
    case 'unsynced': return t('The last sync of {projects} did not finish: its newest changes are only on the machine’s disk. Start and stop the machine to sync them.', p)
    case 'unsyncedUnknown': case 'dataNewer': case 'settingsUnreadable': case 'secretsBusy': return dataErrorWords(code, p)
    case 'unreadable': return t('Some profile folders cannot be read ({folders}), so nothing was removed.', p)
    case 'projectNotFound': return t('There is no project «{name}» any more.', p)
    case 'projectName': return t('A project name is 1–64 letters, digits, «.», «_» or «-», not starting with «.».')
    case 'projectFolder': return t('The project’s folder must be a full path.')
    case 'missing': return t('«{path}» is not there any more.', p)
    case 'notAFolder': return t('«{path}» is not a folder.', p)
    case 'ignorePattern': return t('A name to skip is a name, *.ext or prefix*, without «/».')
    case 'projectExists': return t('The profile has a project named «{name}» already.', p)
    case 'projectOverlaps': return t('{folder} is inside the folder of project «{project}», or holds it.', p)
    case 'projectHome': case 'projectOwnData': case 'projectKeys': case 'projectFolderUsed': return projectPlaceWords(code, p)
    case 'chooseFolderAgain': return t('Choose the folder again.')
    case 'notInProject': return t('«{path}» is not a file of the project.', p)
    case 'finderFailed': return desktopPlatform() === 'windows' ? t('File Explorer could not show it.') : desktopPlatform() === 'linux' ? t('The file manager could not show it.') : t('Finder could not show it.')
    case 'blockedHost': return t('Type a host name of two parts or more, such as telemetry.example.com.')
    case 'blockedWildcard': return t('No «*.» needed: {host} blocks every name under it already.', p)
    case 'tooBroad': return t('{host} is too broad to block: it is a public suffix or holds a coding tool’s own service. Name the telemetry host itself.', p)
    case 'envVariable': return t('An environment variable is NAME=value in plain characters.')
    case 'byPreset': return t('{host} is blocked by the {preset} preset: turn the preset off to allow it.', p)
    case 'notBlocked': return t('{host} is not on the block list.', p)
    case 'proxyAddress': return t('Type the proxy’s address as host:port.')
    case 'proxyHost': return t('The proxy’s host must be a host name or an IP address.')
    case 'proxyPort': return t('The proxy’s port must be between 1 and 65535.')
    case 'proxyLogin': return t('The user and password must be 1–255 characters without control characters.')
    case 'proxyPassword': return t('Type the password for this user.')
    case 'proxyLine': return proxyLineWords(p.why ?? '')
    case 'proxyNotFound': case 'proxyDuplicate': case 'proxyInUse': case 'proxyName': return proxyLibraryErrorWords(code, p)
    case 'passwordTwice': return t('The password was given twice.')
    case 'secretMissing': return t('The exit’s password or keys are missing from the secret store: set the exit again.')
    case 'wireGuard': return t('This WireGuard file cannot be used: {problem}', p)
    case 'screen': case 'browserValue': case 'browserCores': case 'browserOpen': case 'browserData':
    case 'browserFailed': case 'browserLate': case 'cookieFile': case 'browserAddon': case 'browserUpdate':
    case 'appUpdate': case 'pageAddress': case 'viewClosed': case 'transfer': case 'nativeHostValue':
      return browserErrorWords(code, p)
    case 'machineLate': return t('The machine did not answer in time.')
    case 'apiKey': return t('An API key is 8–512 letters, digits and «_ - . : /», on one line.')
    case 'endpointValue': return endpointWords(p.why ?? '')
    case 'endpointInUse': return t('Claude Code uses this endpoint: switch it to Anthropic first.')
    case 'variableValue': return variableWords(p.why ?? '')
    case 'onlySignIn': return t('{harness} reads no API key: it can only sign in.', p)
    case 'notInstalled': return t('{harness} is not installed in this profile.', p)
    case 'accounts': return accountsErrorWords(p)
    case 'noExit': return t('The machine has no way out to the network.')
    case 'exitDown': return exitDownWords(p.why ?? '')
    case 'exitPin': case 'entryIncompatible': case 'torBridge': case 'sshExit': case 'hostBuildTrustDigest': case 'hostBuildTool': case 'hostBuildScan': case 'profileMeta':
      return extraDomainErrorWords(code, p)
    case 'terminalEnded': return t('The terminal has ended.')
    case 'terminalAppFailed': return t('Terminal did not open.')
    case 'externalApp': return externalAppErrorWords(p)
    case 'clipboard': return t('The clipboard could not be read.')
    case 'logDays': return t('Keep the log at least a day.')
    case 'machineSetup': return t('The machine could not be set up.')
    case 'networkStopped': return t('The machine’s network stopped: nothing it sends gets out. Restart the machine.')
    case 'machineCrashed': return t('The part of anclav that runs the machine stopped unexpectedly. Restart the machine.')
    case 'agentSilent': return t('The system in the machine did not answer as it started. Restart the machine.')
    case 'agentFailed': return t('The system in the machine could not start what anclav needs. Restart the machine.')
    case 'bootStopped': return t('The machine stopped as it started.')
    case 'statusUnreadable': return t('anclav could not read how this machine stands.')
    case 'projectTooLarge': return t('The project is larger than its limit of {limit} GB.', p)
    case 'diskNearlyFull': return t('This computer’s disk is nearly full: the sync waits for space.')
    case 'bothChanged': return t('«{path}» changed differently on both sides: settle it with git on one side.', p)
    case 'syncUnreachable': return t('The sync cannot reach the machine; it tries again.')
    case 'syncBroke': return t('The sync with the machine broke off; it tries again.')
    case 'syncFailed': return t('The sync stopped working. Restart the machine.')
    case 'projectFolderGone': case 'projectFolderReplaced': case 'massDeletion': case 'gitObjectsWaiting': return projectFolderWords(code, p)
    case 'syncRefused': return syncRefusedWords(p)
    case 'noAccount': return t('Your account on this computer could not be read, so nothing is synced.')
    case 'file': return fileWords(p.why ?? '')
    case 'fileName': return t('A name cannot be empty, «.» or «..», or hold «/».')
    case 'chooseFilesAgain': return t('Choose the files again.')
    case 'onServer': case 'serverCpuIdentityUnsupported': case 'serverPartSkew': case 'serverNotFound': case 'serverUnusable':
    case 'serverInUse': case 'serverIsEntry': case 'serverDirectHostLimit': case 'directHostUnsupported': case 'serverValue':
    case 'noServerPart': case 'serverPartFailed': case 'serverKeySetup': case 'exitKeyStaysHere': case 'serverProfileNotDeleted':
    case 'directHostUser': case 'rootUser': case 'serverNeedsRoot': case 'serverIsVia': case 'serverSwapNoRoom': case 'sshExitRouted':
      return serverErrorWords(code, p)
    case 'encryption': return encryptionWords(p.why ?? '', p)
    case 'storeLocked': case 'storePassword': case 'storeSignedOut': case 'storeMissing': case 'storeLate': case 'storeFailed': case 'storePlace': case 'storeSame': case 'recoveryKey':
      return storeErrorWords(code, p) ?? t('Something went wrong.')
    case 'folderNotFound': case 'folderExists': case 'folderValue':
    case 'templateNotFound': case 'templateExists': case 'templateValue':
    case 'bundle': case 'vaultNotFound': case 'vaultValue': case 'snapshotNotFound': case 'snapshot':
      return collectionErrorWords(code, p)
  }
}

function dataErrorWords(code: CoreErrorCode, p: Record<string, string>): string {
  if (code === 'dataNewer') return t('This data was changed by a newer anclav (data format {format}; this one knows up to {own}), so nothing was changed. Update anclav. To go back to this version on purpose, run «anclav doctor --downgrade-data» in a terminal: what only the newer version knows is then lost.', p)
  if (code === 'settingsUnreadable') return t('anclav cannot read its settings file ({file}), so machines are not started and their routes are not checked. Fix the file (a copy is kept beside it), or update anclav if a newer version wrote it. Removing it instead turns the global entry hop and every other setting back to the defaults.', p)
  if (code === 'secretsBusy') return t('Another anclav is moving your secrets or changing how they are kept. Try again when it finishes.')
  return t('anclav cannot tell whether this profile’s last project sync finished: its disk is encrypted and locked. Start the machine and stop it to sync, then delete it. To delete it anyway, run «anclav rm {id} --force» in a terminal: changes not yet synced to this computer are lost.', p)
}

function collectionErrorWords(code: CoreErrorCode, p: Record<string, string>): string {
  if (code === 'bundle') return bundleErrorWords(p.why ?? '', p)
  if (code === 'vaultNotFound' || code === 'vaultValue') return vaultErrorWords(code, p)
  if (code === 'snapshotNotFound' || code === 'snapshot') return snapshotErrorWords(code, p)
  if (code === 'templateNotFound' || code === 'templateExists' || code === 'templateValue') return templateErrorWords(code, p)
  return folderErrorWords(code as 'folderNotFound' | 'folderExists' | 'folderValue', p)
}

/** Why no published guest image could be had (`image_download.rs` `why`). */
function imageReleaseWords(why: string, p: Record<string, string>): string {
  switch (why) {
    case 'notPublished': return desktopPlatform() === 'windows'
      ? t('No VM runtime is published yet. Import an existing runtime folder.')
      : t('No VM runtime is published yet: build it yourself and import it.')
    case 'otherVersion': return t('The published VM runtime is for another version of anclav: update the app.')
    case 'untrusted': return t('The downloaded VM runtime failed its check and was not used. Try again later.')
    case 'noSpace': return t('Not enough free disk space for the VM runtime: {need} needed, {free} free.', { need: sizeText(Number(p.need)), free: sizeText(Number(p.free)) })
    case 'cancelled': return t('The download was cancelled.')
    default: return t('Something went wrong inside the app.')
  }
}

/** Why profile container encryption was refused or failed (`error_codes.rs`). */
function encryptionWords(why: string, p: Record<string, string>): string {
  switch (why) {
    case 'localUnsupported': return t('Local disk encryption is not available on this computer.')
    case 'serverNoGocryptfs': return t('Server «{name}» does not have gocryptfs and FUSE available.', p)
    case 'missingKey': return t('The disk encryption key is missing from the secret store.')
    case 'containerFailed': return t('The encrypted disk container could not be opened or locked.')
    default: return t('Something went wrong inside the app.')
  }
}

function proxyLibraryErrorWords(
  code: 'proxyNotFound' | 'proxyDuplicate' | 'proxyInUse' | 'proxyName',
  p: Record<string, string>,
): string {
  switch (code) {
    case 'proxyNotFound': return t('This saved proxy does not exist any more.')
    case 'proxyDuplicate': return t('A saved proxy with the same type, address and user already exists.')
    case 'proxyInUse': return t('Profiles {profiles} still use this proxy.', p)
    case 'proxyName': return t('A proxy name must be at most {max} characters without control characters.', p)
  }
}

/** Browser command errors (`browser_settings.rs`, `browser_addons.rs`, `browser_update.rs`, `browser.rs`). */
function browserErrorWords(
  code: 'screen' | 'browserValue' | 'browserCores' | 'browserOpen' | 'browserData'
    | 'browserFailed' | 'browserLate' | 'cookieFile' | 'browserAddon' | 'browserUpdate' | 'appUpdate'
    | 'pageAddress' | 'viewClosed' | 'transfer' | 'nativeHostValue',
  p: Record<string, string>,
): string {
  switch (code) {
    case 'screen': return t('This screen size is not one the browser offers.')
    case 'browserValue': return browserValueWords(p.what ?? '')
    case 'browserCores': return t('The browser cannot show more cores than the machine has ({machine}).', p)
    case 'browserOpen': return t('The profile’s browser is open: close it first.')
    case 'browserData': return t('The browser’s data could not be changed in the machine.')
    case 'browserFailed': return t('The browser stopped as it started.')
    case 'browserLate': return t('The browser showed no screen in time.')
    case 'cookieFile': return cookieFileWords(p.why ?? '')
    case 'browserAddon': return browserAddonWords(p.why ?? '')
    case 'browserUpdate': return browserUpdateWords(p.why ?? '')
    case 'appUpdate': return p.why === 'notPublished' ? t('No anclav release is published on GitHub yet.') : browserUpdateWords(p.why ?? '')
    case 'pageAddress': return t('A page to open must be an http or https address.')
    case 'viewClosed': return t('The browser’s screen is closed.')
    case 'transfer': return transferErrorWords(p.why ?? '')
    case 'nativeHostValue': return nativeHostValueWords(p.why ?? '')
  }
}

/** Why checking or downloading upstream Camoufox releases failed (`browser_update.rs` `update_error_why`). */
function browserUpdateWords(why: string): string {
  switch (why) {
    case 'rateLimited': return t('GitHub Releases rate limit reached. Try again in a few minutes.')
    case 'blockedByNetwork': return t('A proxy or filter on this network blocked the request to GitHub Releases.')
    case 'untrustedCertificate': return t('A proxy or security software on this network intercepts secure connections, so GitHub Releases could not be verified.')
    case 'automaticProxy': return desktopPlatform() === 'windows' ? t('This computer finds its proxy through an automatic configuration, which anclav does not use. In PowerShell or Command Prompt, run: setx ANCLAV_HOST_PROXY http://<proxy>:<port> with the address of your proxy, then quit and reopen anclav.') : desktopPlatform() === 'linux' ? t('This computer finds its proxy through an automatic configuration, which anclav does not use. Run export ANCLAV_HOST_PROXY=http://<proxy>:<port> with the address of your proxy before starting anclav.') : t('This computer finds its proxy through an automatic configuration, which anclav does not use. In Terminal, run: launchctl setenv ANCLAV_HOST_PROXY http://<proxy>:<port> with the address of your proxy, then quit and reopen anclav.')
    case 'notFound': return t('Browser releases could not be found on GitHub.')
    case 'timedOut': return t('Checking GitHub Releases timed out. Try again later.')
    case 'unreachable': return t('Could not reach GitHub Releases from this computer. Check your internet connection.')
    case 'malformed': return t('GitHub Releases returned an unreadable response.')
    case 'noArm64Asset': return t('A Linux arm64 asset is not attached to this release yet.')
    case 'tooLarge': return t('The browser download exceeded the allowed size limit.')
    case 'checksumMismatch': return t('The downloaded browser package failed its checksum check and was not used.')
    case 'invalidArchive': return t('The downloaded browser file is not a valid archive.')
    case 'cancelled': return t('The browser download was cancelled.')
    default: return t('Something went wrong inside the app.')
  }
}

/** Folder command errors (`folders.rs`). */
function folderErrorWords(code: 'folderNotFound' | 'folderExists' | 'folderValue', p: Record<string, string>): string {
  if (code === 'folderNotFound') return t('This folder is not there any more.')
  if (code === 'folderExists') return t('A folder named «{name}» exists already.', p)
  switch (p.why ?? '') {
    case 'empty': return t('Give the folder a name.')
    case 'tooLong': return t('A folder name is at most {max} characters.', p)
    case 'control': return t('A folder name cannot hold line breaks or other control characters.')
    case 'color': return t('Choose one of the folder colours.')
    case 'tooMany': return t('You can keep at most {max} folders.', p)
    default: return t('Something went wrong inside the app.')
  }
}

function templateErrorWords(code: 'templateNotFound' | 'templateExists' | 'templateValue', p: Record<string, string>): string {
  if (code === 'templateNotFound') return t('This template is not there any more.')
  if (code === 'templateExists') return t('A template named «{name}» exists already.', p)
  switch (p.why ?? '') {
    case 'empty': return t('Give the template a name.')
    case 'tooLong': return t('A template name is at most {max} characters.', p)
    case 'control': return t('A template name cannot hold line breaks or other control characters.')
    case 'tooMany': return t('You can keep at most {max} templates.', p)
    default: return t('Something went wrong inside the app.')
  }
}

/** Profile Vault command errors (`profile_vault.rs`). */
function vaultErrorWords(code: 'vaultNotFound' | 'vaultValue', p: Record<string, string>): string {
  if (code === 'vaultNotFound') return t('This vault entry is not there any more.')
  switch (p.why ?? '') {
    case 'emptyLabel': return t('Give this vault entry a label.')
    case 'labelTooLong': return t('A vault label is at most {max} characters.', p)
    case 'usernameTooLong': return t('A username is at most {max} characters.', p)
    case 'urlTooLong': return t('A website address is at most {max} characters.', p)
    case 'secretTooLong': return t('A secret is at most {max} characters.', p)
    case 'notesTooLong': return t('Notes are at most {max} characters.', p)
    case 'controlChars': return t('This field cannot hold control characters.')
    case 'invalidTotp': return t('Enter a valid Base32 secret or an otpauth://totp/ URI.')
    case 'tooMany': return t('A profile vault can hold at most {max} entries.', p)
    case 'noTotp': return t('This entry has no 2FA secret.')
    default: return t('Something went wrong inside the app.')
  }
}

/** Browser session transfer errors (`browser_transfer.rs`). */
function transferErrorWords(why: string): string {
  switch (why) {
    case 'invalidUrl': return t('The target address must be an http or https address.')
    case 'tooManyCookies': return t('Too many cookies in the session transfer.')
    case 'payloadTooLarge': return t('The session transfer payload is too large.')
    case 'invalidCookie': return t('The session transfer contains an invalid cookie.')
    case 'browserCloseTimedOut': return t('The profile’s browser did not close in time for cookie import.')
    default: return t('Something went wrong inside the app.')
  }
}

/** Native Messaging host ID validation errors (`browser_transfer.rs`). */
function nativeHostValueWords(why: string): string {
  switch (why) {
    case 'chromeId': return t('A Chrome extension ID must be 32 lowercase letters from a to p.')
    case 'firefoxId': return t('A Firefox add-on ID must be name@domain or a UUID in curly braces.')
    default: return t('Something went wrong inside the app.')
  }
}

/** Exit pin, entry hop incompatibility, and host build errors. */
function extraDomainErrorWords(
  code: 'exitPin' | 'entryIncompatible' | 'torBridge' | 'sshExit' | 'hostBuildTrustDigest' | 'hostBuildTool' | 'hostBuildScan' | 'profileMeta',
  p: Record<string, string>,
): string {
  switch (code) {
    case 'profileMeta': return profileMetaErrorWords(p)
    case 'exitPin': return p.why === 'ip'
      ? t('The pinned IP must be a valid IPv4 or IPv6 address.')
      : t('The pinned country must be a two-letter country code.')
    case 'entryIncompatible': return entryIncompatibleWords(p.why ?? '')
    case 'torBridge': return torBridgeErrorWords(p)
    case 'sshExit': return sshExitErrorWords(p.why ?? '')
    case 'hostBuildTrustDigest': return p.why === 'changed'
      ? t('Build scripts changed since the last scan. Review the updated scripts and approve again.')
      : t('The computer bridge trust digest must be 64 lowercase hexadecimal characters.')
    case 'hostBuildTool': return t('«{tool}» is not a program name.', p)
    case 'hostBuildScan': return hostBuildScanWords(p.why ?? '')
  }
}

/** Host build directory scan errors (`host_build.rs` `scan_error_why`). */
function hostBuildScanWords(why: string): string {
  switch (why) {
    case 'symlink': return t('The project contains a symlink pointing outside the project folder. Remove or replace it, then try again.')
    case 'hardlink': return t('The project contains a hard-linked file, which cannot be approved for the computer bridge. Replace it with a regular copy, then try again.')
    case 'specialFile': return t('The project contains a special file such as a socket or device node. Remove it from the project folder, then try again.')
    case 'invalidPath': return t('The project folder path is not valid for the computer bridge. Re-add the project folder and try again.')
    case 'unreadable': default: return t('The project’s build scripts could not be read. Check that the project folder exists and is accessible, then try again.')
  }
}

function entryIncompatibleWords(why: string): string {
  switch (why) {
    case 'wireguardExit': return t('A WireGuard exit cannot be chained over a TCP entry hop.')
    case 'wireguardOverWireguard': return t('A WireGuard exit cannot be chained over a WireGuard entry hop.')
    case 'torExit': return t('An entry hop cannot be combined with a Tor exit. Use Tor bridges instead.')
    case 'sshExit': return t('An entry hop cannot be combined with an SSH Proxy exit.')
    case 'sshRemote': return t('An SSH server entry hop is not available for remote profiles.')
    default: return t('Something went wrong inside the app.')
  }
}

function sshExitErrorWords(why: string): string {
  switch (why) {
    case 'host': return t('Enter a valid SSH host name or IP address.')
    case 'port': return t('The SSH port must be between 1 and 65535.')
    case 'user': return t('Enter a valid SSH username.')
    case 'hostKey': return t('Verify and trust a valid SSH host key before saving.')
    case 'privateKey': return t('Provide a valid PEM or OpenSSH private key.')
    case 'passphrase': return t('The SSH key passphrase cannot contain control characters.')
    case 'url': return t('The SSH address format is not valid.')
    case 'keyscan': return t('Could not fetch the SSH host key from this server. Check the host, port, and network.')
    case 'jump': return t('The jump host configuration is not valid.')
    case 'remoteJumpKey': return t('For a remote profile, paste the target server’s public host key and confirm its fingerprint.')
    case 'keyFileExpired': return t('The key file you picked is no longer kept. Load it from the file again.')
    default: return t('The SSH Proxy configuration is not valid.')
  }
}

function torBridgeErrorWords(p: Record<string, string>): string {
  switch (p.why) {
    case 'tooMany': return t('At most {max} Tor bridge lines are allowed.', p)
    case 'tooLong': return t('Each Tor bridge line must be at most {max} characters.', p)
    case 'control': return t('Tor bridge lines cannot contain control characters.')
    default: return t('Invalid Tor bridge line. Use obfs4, snowflake, webtunnel, or IP:port format.')
  }
}
