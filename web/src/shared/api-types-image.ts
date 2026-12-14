/* The guest image out of the box (apps/desktop/src/image_download.rs,
   ADR 0027): what is published and the download's progress; part of
   `api-types.ts`. */
import type { CoreErrorData } from './core-error-types'

/** A download under way, or (as an event, once) how it ended. */
export type ImageDownload =
  | { state: 'running'; step: 'download' | 'check' | 'import'; done: number; total: number }
  | { state: 'done'; image: string }
  | { state: 'upToDate' }
  | { state: 'failed'; error: CoreErrorData }
  | { state: 'cancelled' }

export type ImageOffer = {
  /** The image the app has; none before the first. */
  current: string | null
  state: 'available' | 'upToDate' | 'notPublished' | 'otherVersion'
  /** The published image and what downloading it takes (`available` only). */
  image: string | null
  bytes: number | null
  /** The download under way; an ended one is not told again. */
  download: ImageDownload | null
}

export type BrowserUpdateCheck = {
  currentTag: string
  latestTag: string
  updateAvailable: boolean
  releaseName?: string | null
  publishedAt: string | null
  releaseNotes: string
  prerelease: boolean
  hasArm64Asset: boolean
  assetBytes?: number | null
  browserInstalledInImage: boolean
  overrideInstalled?: boolean
  overrideTag?: string | null
}

export type BrowserUpdateProgress =
  | { state: 'running'; tag: string; done: number; total: number }
  | { state: 'done'; tag: string; done: number; total: number }
  | { state: 'failed'; tag: string; done: number; total: number; error: CoreErrorData }
  | { state: 'cancelled'; tag: string; done: number; total: number }

/** `outdated`: built for another version of anclav, machines do not start from it. */
export type ImageInfo = {
  id: string
  kernel: string
  built: string
  sizeMib: number
  outdated: boolean
  browserVersion?: string
  hasBrowser?: boolean
}

export type LocalImage = {
  path: string
  displayPath: string
  id: string
  kernel: string
  built: string
  sizeMib: number
  hasBrowser: boolean
}

export type ImageApi = {
  /** Asks the address what is published (from this computer). */
  imageOffer(): Promise<ImageOffer>
  /** Starts the download unless one runs; its progress comes as events. */
  imageDownload(): Promise<void>
  /** Stops it; what arrived stays for the next try. */
  imageDownloadCancel(): Promise<void>
  onImageDownload(listener: (download: ImageDownload) => void): () => void
  /** Read-only check for a ready compatible guest image already on disk. */
  findLocalImage(): Promise<LocalImage | null>
  /** Checks GitHub Releases for a newer Camoufox browser build (from this computer). */
  checkBrowserUpdate(): Promise<BrowserUpdateCheck>
  /** Starts downloading and installing the latest arm64 Camoufox release. */
  downloadBrowserUpdate(expectedTag?: string): Promise<void>
  /** Requests cooperative cancellation of an active Camoufox download. */
  cancelBrowserUpdate(): Promise<void>
  /** Returns the active Camoufox download progress, or null when idle. */
  browserUpdateStatus(): Promise<BrowserUpdateProgress | null>
  /** Subscribes to live Camoufox browser download progress events. */
  onBrowserUpdateProgress(listener: (progress: BrowserUpdateProgress) => void): () => void
}
