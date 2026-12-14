/* Words shared by the first-run screen and Settings → Guest image about the
   guest image's download (ADR 0027). */
import type { ImageDownload } from '~/shared/api'
import { t } from '~/shared/i18n'
import { bytesWord } from '~/shared/profile-words'

/** Building the image without a published one (image/builder, then «Import…»). */
export const BUILD_COMMAND = 'image/builder/run-builder.sh build && image/builder/run-builder.sh browser'

/** Where the bytes come from: the app's own download, not a profile's traffic. */
export const DIRECT_LINE = () => t('Downloaded straight from this computer, not through a profile’s exit.')

export function downloadLine(d: Extract<ImageDownload, { state: 'running' }>): string {
  switch (d.step) {
    case 'download': return t('Downloading the VM runtime… {done} of {total}', { done: bytesWord(d.done), total: bytesWord(d.total) })
    case 'check': return t('Checking the VM runtime…')
    case 'import': return t('Installing the VM runtime…')
  }
}
