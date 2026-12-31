/* Browser preview mock for encrypted `.anclav` profile bundles (`api-preview.ts`). */
import type { BundleApi, BundleDiskMode, BundleManifest, ProfileSummary } from './api-types'
import { CoreError } from './core-errors'

const PREVIEW_DISK_ALLOCATED = 1_450_000_000
const PREVIEW_DISK_LOGICAL = 64 * 1024 * 1024 * 1024
const PREVIEW_DEFAULT_DISK_LIMIT = 64 * 1024 ** 3
const PREVIEW_MAX_DISK_BYTES = 256 * 1024 ** 3
const PREVIEW_USER_DATA_BYTES = 185_000_000
const PREVIEW_ARCH = 'aarch64'

export function previewBundleApi(
  later: <T>(value: T) => Promise<T>,
  addImported: (name: string) => ProfileSummary,
  sampleOverride?: Partial<BundleManifest>,
): BundleApi<ProfileSummary> {
  const sampleManifest: BundleManifest = {
    formatVersion: 1,
    exportedAtUnix: Math.floor(Date.now() / 1000) - 3600,
    appVersion: '0.4.3',
    profileName: 'Client A',
    resources: { cores: 4, memoryMib: 4096, diskMib: 64 * 1024 },
    exitKind: 'socks5',
    exitEndpoint: 'de-fra.proxy.example:1080',
    modules: ['browser', 'persona'],
    includesSecrets: true,
    secretCount: 2,
    includesDisk: false,
    requiresDiskConfirmation: false,
    diskLogicalBytes: 0,
    diskAllocatedBytes: 0,
    hostArch: PREVIEW_ARCH,
    includesUserData: false,
    userDataBytes: 0,
    ...sampleOverride,
  }

  return {
    profileBundleInfo: id => later({
      isLocal: true,
      encrypted: false,
      maxDiskBytes: 256 * 1024 ** 3,
      diskExists: id !== 'scratch',
      diskAllocatedBytes: id === 'scratch' ? 0 : PREVIEW_DISK_ALLOCATED,
      diskLogicalBytes: id === 'scratch' ? 0 : PREVIEW_DISK_LOGICAL,
      diskArch: PREVIEW_ARCH,
      userDataAvailable: id !== 'scratch',
      browserRunning: false,
      hasSecrets: id !== 'scratch',
      suggestedFileName: `${id}.anclav`,
    }),
    chooseExportBundlePath: id => later({
      token: `preview-export-${id}`,
      fileName: `${id}.anclav`,
    }),
    chooseImportBundlePath: () => later({
      token: 'preview-import-1',
      fileName: 'client-a.anclav',
    }),
    exportProfileBundle: (_id, _token, passphrase, includeSecrets, includeDisk, legacyFormat = false, diskMode?: BundleDiskMode) => {
      if (passphrase.length < 8) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'bundle', params: { why: 'passphraseTooShort', min: '8' } }))
      }
      const mode: BundleDiskMode = diskMode ?? (includeDisk ? 'full_disk' : 'none')
      const fullDisk = mode === 'full_disk'
      const userData = mode === 'user_data'
      const formatVersion = userData ? 3 : fullDisk && !legacyFormat ? 2 : 1
      return later({
        manifest: {
          ...sampleManifest,
          formatVersion,
          includesSecrets: includeSecrets,
          includesDisk: fullDisk,
          diskAllocatedBytes: fullDisk ? PREVIEW_DISK_ALLOCATED : 0,
          diskLogicalBytes: fullDisk ? PREVIEW_DISK_LOGICAL : 0,
          diskArch: fullDisk ? PREVIEW_ARCH : undefined,
          includesUserData: userData,
          userDataBytes: userData ? PREVIEW_USER_DATA_BYTES : 0,
        },
        outputBytes: fullDisk ? 420_000_000 : userData ? 48_000_000 : 12_400,
        fileName: 'profile.anclav',
        revealToken: 'preview-reveal-1',
      })
    },
    revealBundleFile: () => later(undefined),
    inspectProfileBundle: (_token, passphrase) => {
      if (!passphrase) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'bundle', params: { why: 'invalidPassphraseOrCorrupt' } }))
      }
      return later(sampleManifest)
    },
    importProfileBundle: (_token, passphrase, name, approvedDiskBytes) => {
      if (!passphrase) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'bundle', params: { why: 'invalidPassphraseOrCorrupt' } }))
      }
      const diskBytes = sampleManifest.includesDisk ? sampleManifest.diskLogicalBytes : 0
      const limit = Math.min(approvedDiskBytes ?? PREVIEW_DEFAULT_DISK_LIMIT, PREVIEW_MAX_DISK_BYTES)
      if (diskBytes > PREVIEW_MAX_DISK_BYTES) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'bundle', params: { why: 'tooLarge' } }))
      }
      if (diskBytes > limit) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'bundle', params: { why: 'largeDiskConfirmationRequired' } }))
      }
      return later(addImported(name?.trim() || sampleManifest.profileName))
    },
  }
}
