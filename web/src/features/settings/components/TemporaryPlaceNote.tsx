/* Says that the app runs from a place gone when it quits (macOS App
   Translocation, an AppImage anclav cannot name for later), so nothing other
   apps keep (SSH hosts, MCP clients, the browser extension's helper) can point
   at it, whether connections that named a dead path were turned off, and
   which apps keep one in a file anclav does not change. Shown in each of
   those sections. */
import type { AppSettings } from '~/shared/api'
import { t } from '~/shared/i18n'

type Ssh = AppSettings['ssh']
export type TemporaryPlace = NonNullable<Ssh['temporaryPlace']>

function placeWords(place: TemporaryPlace): string {
  switch (place) {
    case 'appTranslocated':
      return t('anclav.app is running from a temporary App Translocation path. Move anclav.app to /Applications so SSH and MCP paths stay valid.')
    case 'appImageShared':
      return t('The anclav AppImage is in a folder other people on this computer can change. Move it to a folder of your own so SSH, MCP and browser extension paths stay valid.')
    case 'appImageMissing':
      return t('anclav cannot find the AppImage file it was started from. Start anclav from its AppImage so SSH, MCP and browser extension paths stay valid.')
    case 'cliLauncherNotWritten':
      return t('anclav could not write its launcher in its data folder. Make sure that folder can be written and restart anclav so SSH, MCP and browser extension paths stay valid.')
  }
}

export function TemporaryPlaceNote({ ssh }: { ssh: Pick<Ssh, 'temporaryPlace' | 'integrationsOff' | 'integrationsByHand'> | undefined }) {
  if (!ssh?.temporaryPlace) return null
  return (
    <p className="ps-6 pt-1 pb-2 text-xs text-warning-foreground">
      {placeWords(ssh.temporaryPlace)}
      {ssh.integrationsOff ? ` ${t('Connections that named a path that no longer works were turned off.')}` : null}
      {ssh.integrationsByHand?.length
        ? ` ${t('The anclav connection in {apps} names a path that no longer works, in a file anclav does not change (it has comments). Remove it there.', { apps: ssh.integrationsByHand.join(', ') })}`
        : null}
    </p>
  )
}
