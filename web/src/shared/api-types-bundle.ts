/* Encrypted single-file profile bundle (`.anclav`) IPC shapes; part of `api-types.ts`. */

export type BundleResources = { cores: number; memoryMib: number; diskMib: number }

export type BundleDiskMode = 'none' | 'full_disk' | 'user_data'

export type BundlePathChoice = {
  token: string
  fileName: string
}

export type BundleExportInfo = {
  isLocal: boolean
  encrypted: boolean
  diskExists: boolean
  diskAllocatedBytes: number
  diskLogicalBytes: number
  maxDiskBytes: number
  diskArch: string
  userDataAvailable: boolean
  browserRunning: boolean
  hasSecrets: boolean
  suggestedFileName: string
}

export type BundleManifest = {
  formatVersion: number
  exportedAtUnix: number
  appVersion: string
  profileName: string
  resources: BundleResources
  exitKind: string
  exitEndpoint?: string
  modules: string[]
  includesSecrets: boolean
  secretCount: number
  includesDisk: boolean
  requiresDiskConfirmation: boolean
  diskLogicalBytes: number
  diskAllocatedBytes: number
  diskArch?: string
  hostArch: string
  includesUserData: boolean
  userDataBytes: number
}

export type BundleExportResult = {
  manifest: BundleManifest
  outputBytes: number
  fileName: string
  revealToken: string
}

export type BundleApi<Summary> = {
  profileBundleInfo(id: string): Promise<BundleExportInfo>
  chooseExportBundlePath(id: string): Promise<BundlePathChoice | null>
  chooseImportBundlePath(): Promise<BundlePathChoice | null>
  exportProfileBundle(
    id: string,
    pathToken: string,
    passphrase: string,
    includeSecrets: boolean,
    includeDisk: boolean,
    legacyFormat?: boolean,
    diskMode?: BundleDiskMode,
  ): Promise<BundleExportResult>
  revealBundleFile(token: string): Promise<void>
  inspectProfileBundle(pathToken: string, passphrase: string): Promise<BundleManifest>
  importProfileBundle(pathToken: string, passphrase: string, name?: string | null, approvedDiskBytes?: number): Promise<Summary>
}
