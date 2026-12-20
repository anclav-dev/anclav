/* The top bar's exit item («US») and its popover: the exit itself (its
   name, or its kind when it has none), the address the internet sees, its country, the entry hop before the
   exit when there is one, and the last leak check — then «Open network
   settings». The profile's full record and its entry hop are read when the
   popover opens (its body mounts then); their rows show a skeleton until then. (The core knows no
   city for an address, so the country stands alone.) */
import { useEffect, useState } from 'react'
import { RouteIcon } from 'lucide-react'

import type { ProfileView } from '~/features/profile'
import { api, type EntryRouteView, type ExitAddress, type ProfileDetail } from '~/shared/api'
import { entrySummary } from '~/shared/entry-form'
import { t, tn } from '~/shared/i18n'
import { exitDownWords, whyWords } from '~/shared/network-words'
import { agoWords, countryName, exitLabel } from '~/shared/profile-words'
import { safeServerAlias } from '~/shared/server-words'
import { Dot } from '~/shared/ui/dot'
import { Flag } from '~/shared/ui/flag'
import { Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import type { TopBarProfile } from './ProfileTopBarActions'
import { Fact, FactList, FactPopover, PopoverHead } from './TopBarFacts'

type Loaded = { id: string; detail: ProfileDetail | null; entry: EntryRouteView | null }

/** The profile's record and entry hop, read each time the popover opens. */
function useExitDetail(profileId: string): Loaded | null {
  const [loaded, setLoaded] = useState<Loaded | null>(null)
  useEffect(() => {
    let live = true
    Promise.allSettled([api.getProfile(profileId), api.getProfileEntry(profileId)]).then(([detail, entry]) => {
      if (!live) return
      setLoaded({
        id: profileId,
        detail: detail.status === 'fulfilled' ? detail.value : null,
        entry: entry.status === 'fulfilled' ? entry.value.effective : null,
      })
    })
    return () => { live = false }
  }, [profileId])
  return loaded?.id === profileId ? loaded : null
}

/** The exit's own name (a saved proxy's, the server's), or null for an exit
 *  without one — then its kind word stands alone. */
function exitName(profile: TopBarProfile, detail: ProfileDetail | null): string | null {
  if (profile.runtimeMode === 'direct_host') return safeServerAlias(profile.serverName) ?? t('Direct VPS')
  if (profile.location === 'server' && profile.exit === 'system') {
    return safeServerAlias(profile.serverName) ?? t('Remote server')
  }
  return detail?.exitView.savedProxyName?.trim() || null
}

function CheckFact({ profile, detail }: { profile: TopBarProfile; detail: ProfileDetail | null }) {
  if (profile.exitDown) return <><Dot tone="attention" /><span className="truncate">{exitDownWords(profile.exitDown)}</span></>
  if (profile.pinMismatch) return <><Dot tone="attention" /><span>{t('Pinned exit mismatch')}</span></>
  const check = detail?.check
  if (!check) return <span className="text-muted-foreground">{t('Not checked yet')}</span>
  return (
    <>
      <Dot tone={check.ok ? 'ok' : 'broken'} />
      <span>{check.ok ? t('No leaks') : tn(check.findings.length, { one: '{n} leak', other: '{n} leaks' })}</span>
      <span className="text-muted-foreground">· {agoWords(check.at)}</span>
    </>
  )
}

function ExitFacts({ profile, addr, running }: {
  profile: TopBarProfile
  addr: ExitAddress | null
  running: boolean
}) {
  const loaded = useExitDetail(profile.id)
  const wait = <Skeleton className="h-3 w-28" />
  const name = loaded ? exitName(profile, loaded.detail) : null
  const code = addr?.country?.toUpperCase()
  return (
    <FactList>
      <Fact label={t('Exit')}>
        {/* Just the exit: its name, whole (a long one wraps), or its kind. */}
        <span data-exit-name className="min-w-0 break-words">
          {loaded ? name ? <VisibleText text={name} /> : exitLabel(profile.exit) : wait}
        </span>
      </Fact>
      {running ? (
        <>
          <Fact label={t('Outside address')}>
            {addr === null ? wait : addr.ip
              ? <span className="font-mono"><VisibleText text={addr.ip} /></span>
              : <span className="text-muted-foreground">{whyWords(addr.why ?? '') || t('Not found')}</span>}
          </Fact>
          {code ? (
            <Fact label={addr?.city ? t('City, country') : t('Country')}>
              <span className="truncate">
                <Flag code={code} className="me-1.5 align-[-2px]" />
                {addr?.city ? <><VisibleText text={addr.city} />, </> : null}{countryName(code)}
              </span>
            </Fact>
          ) : null}
          {loaded?.entry && loaded.entry.kind !== 'off'
            ? <Fact label={t('Entry hop')}><span className="truncate"><VisibleText text={entrySummary(loaded.entry)} /></span></Fact>
            : null}
          <Fact label={t('Leak check')}>{loaded ? <CheckFact profile={profile} detail={loaded.detail} /> : wait}</Fact>
        </>
      ) : (
        <Fact label={t('Outside address')}><span className="text-muted-foreground">{t('Machine is stopped')}</span></Fact>
      )}
    </FactList>
  )
}

/** The exit item and its popover. */
export function ExitFact({ profile, addr, running, label, onOpenSettings }: {
  profile: TopBarProfile
  addr: ExitAddress | null
  running: boolean
  label: string
  onOpenSettings?: (view: ProfileView) => void
}) {
  return (
    <FactPopover
      fact="exit"
      hint={t('Where this machine\'s internet traffic comes out')}
      label={<><Flag code={running ? addr?.country : null} /><span className="truncate"><VisibleText text={label} /></span></>}
      name={t('Internet exit: {place}', { place: label })}
      title={t('Internet exit')}
      className="min-w-12 max-w-28 shrink @max-[680px]/topbar:hidden"
      width="md"
      head={<PopoverHead icon={<RouteIcon aria-hidden />} title={t('Internet exit')} />}
      foot={onOpenSettings ? {
        icon: <RouteIcon aria-hidden />,
        label: t('Open network settings'),
        onOpen: () => onOpenSettings('network'),
      } : undefined}
    >
      <ExitFacts profile={profile} addr={addr} running={running} />
    </FactPopover>
  )
}
