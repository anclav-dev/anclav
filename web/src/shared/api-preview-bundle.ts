/* Browser preview mock for encrypted `.anclav` profile bundles (`api-preview.ts`). */
import type { BundleApi, BundleManifest, ProfileSummary } from './api-types'
import { CoreError } from './core-errors'

const PREVIEW_DISK_ALLOCATED = 1_450_000_000
const PREVIEW_DISK_LOGICAL = 64 * 1024 * 1024 * 1024

export function previewBundleApi(
  later: <T>(value: T) => Promise<T>,
  addImported: (name: string) => ProfileSummary,
): BundleApi<ProfileSummary> {
  const sampleManifest: BundleManifest = {
    formatVersion: 1,
    exportedAtUnix: Math.floor(Date.now() / 1000) - 3600,
    appVersion: '0.1.0',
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
  }

  return {
    profileBundleInfo: id => later({
      isLocal: true,
      encrypted: false,
      maxDiskBytes: 256 * 1024 ** 3,
      diskExists: id !== 'scratch',
      diskAllocatedBytes: id === 'scratch' ? 0 : PREVIEW_DISK_ALLOCATED,
      diskLogicalBytes: id === 'scratch' ? 0 : PREVIEW_DISK_LOGICAL,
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
    exportProfileBundle: (_id, _token, passphrase, includeSecrets, includeDisk, legacyFormat = false) => {
      if (passphrase.length < 8) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'bundle', params: { why: 'passphraseTooShort', min: '8' } }))
      }
      return later({
        manifest: {
          ...sampleManifest,
          formatVersion: includeDisk && !legacyFormat ? 2 : 1,
          includesSecrets: includeSecrets,
          includesDisk: includeDisk,
          diskAllocatedBytes: includeDisk ? PREVIEW_DISK_ALLOCATED : 0,
          diskLogicalBytes: includeDisk ? PREVIEW_DISK_LOGICAL : 0,
        },
        outputBytes: includeDisk ? 420_000_000 : 12_400,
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
    importProfileBundle: (_token, _passphrase, name) => later(addImported(name?.trim() || sampleManifest.profileName)),
  }
}
