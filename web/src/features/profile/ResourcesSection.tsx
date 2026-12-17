/* What this computer really gives the profile's machine: its cores, memory and
   disk. Real limits, unlike the made-up values of the Device tab. Saved at
   once; a running machine takes new cores or memory at its next start (the
   header says when one waits). A running machine also says what it takes of
   this computer now. */
import { useState } from 'react'
import { ActivityIcon, GaugeIcon, LockIcon } from 'lucide-react'

import { api, type ProfileDetail, type Resources } from '~/shared/api'
import { recommendedResources } from '~/shared/device-sizes'
import { MIB, sizeText } from '~/shared/format'
import { t, tn } from '~/shared/i18n'
import { useUsage } from '~/shared/lib/use-usage'
import { usageWords } from '~/shared/profile-words'
import { CoresRow, DiskRow, MemoryRow } from '~/shared/size-rows'
import { roundedSizeWords } from '~/shared/size-words'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { SettingsFooter, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spotlight } from '~/shared/ui/spotlight'

import { EncryptDiskDialog } from './EncryptDiskDialog'
import { SnapshotsSection } from './SnapshotsSection'

/** What the running machine takes of this computer now. */
function UseRow({ id }: { id: string }) {
  const use = useUsage()?.machines[id]
  return (
    <SettingsRow title={t('Uses now')} icon={<ActivityIcon />}
      description={t('What the machine takes of this computer’s memory and processor right now.')}
      control={use
        ? <span className="text-sm text-muted-foreground tabular-nums">{usageWords(use)}</span>
        : <Skeleton className="h-4 w-32" />} />
  )
}

function DiskEncryptionRow({ profile, onEncrypt }: { profile: ProfileDetail; onEncrypt: () => void }) {
  if (profile.encrypted) {
    return (
      <SettingsRow
        title={t('Environment encryption')}
        icon={<LockIcon />}
        description={profile.location === 'local'
          ? t('AES-256 encrypted container on this computer; key kept in the vault.')
          : t("Encrypts this profile's disk on the server with gocryptfs; the key stays in this computer's secret store.")}
        control={(
          <Badge variant="quiet" className="gap-1">
            <LockIcon aria-hidden />
            {t('Encrypted')}
          </Badge>
        )}
      />
    )
  }
  if (profile.location === 'local') {
    const running = profile.state === 'running'
    const transitioning = profile.state === 'starting' || profile.state === 'stopping'
    return (
      <SettingsRow
        title={t('Environment encryption')}
        icon={<LockIcon />}
        description={transitioning
          ? t('Wait for the machine to finish changing state.')
          : running
            ? t('Stops this machine cleanly and converts its disk to an AES-256 encrypted container.')
            : t('Protect this profile’s disk with AES-256 encryption on this computer.')}
        control={(
          <Button size="sm" variant="outline" disabled={transitioning} onClick={onEncrypt}>
            {running ? t('Stop & encrypt') : t('Encrypt environment…')}
          </Button>
        )}
      />
    )
  }
  return (
    <SettingsRow
      title={t('Environment encryption')}
      icon={<LockIcon />}
      description={t('Enable when creating a server profile.')}
      control={<span className="text-xs text-muted-foreground">{t('Off')}</span>}
    />
  )
}

export function ResourcesSection({ profile, onChange }: { profile: ProfileDetail; onChange: (p: ProfileDetail) => void }) {
  const [applying, setApplying] = useState(false)
  const [encryptOpen, setEncryptOpen] = useState(false)
  const r = profile.resources
  const sizes = profile.sizes
  const baseRecommended = sizes.recommended ?? recommendedResources(sizes)
  const recommended: Resources = {
    cores: Math.min(baseRecommended.cores, sizes.maxCores),
    memoryMib: Math.max(sizes.minMemoryMib, Math.min(baseRecommended.memoryMib, sizes.maxMemoryMib)),
    diskMib: Math.max(sizes.minDiskMib, Math.min(baseRecommended.diskMib, sizes.maxDiskMib)),
  }
  const matchesRecommended =
    r.cores === recommended.cores && r.memoryMib === recommended.memoryMib && r.diskMib === recommended.diskMib
  const save = (change: Partial<Resources>) =>
    api.updateResources(profile.id, { ...r, ...change }).then(onChange)
  const applyRecommended = () => {
    if (applying) return
    setApplying(true)
    save(recommended).catch(showError).finally(() => setApplying(false))
  }
  const hostLine = `${roundedSizeWords(sizes.maxMemoryMib)} · ${tn(sizes.maxCores, { one: '{n} core', other: '{n} cores' })} · ${sizeText(sizes.comfortableDiskMib * MIB)}`
  const recommendedLine = `${roundedSizeWords(recommended.memoryMib)} · ${tn(recommended.cores, { one: '{n} core', other: '{n} cores' })} · ${roundedSizeWords(recommended.diskMib)}`
  return (
    <>
      <Spotlight target="profile:resources">
        <SettingsSection title={t('Resources')} icon={<GaugeIcon aria-hidden />}>
          <CoresRow sizes={sizes} value={r.cores} onSave={cores => save({ cores })}
            description={t('A real limit: cores of this computer the machine may use.')} />
          <MemoryRow sizes={sizes} value={r.memoryMib} onSave={memoryMib => save({ memoryMib })}
            description={t('A real limit: the most of this computer’s memory the machine may take.')} />
          <DiskRow sizes={sizes} value={r.diskMib} onSave={diskMib => save({ diskMib })}
            description={t('A disk only grows: what was written to it stays.')} />
          <DiskEncryptionRow profile={profile} onEncrypt={() => setEncryptOpen(true)} />
          {profile.location === 'local' && profile.state === 'running' ? <UseRow id={profile.id} /> : null}
          <SettingsFooter>
            <span className="text-xs text-muted-foreground tabular-nums">
              {t('This computer: {host} free · Recommended: {recommended}', { host: hostLine, recommended: recommendedLine })}
            </span>
            {!matchesRecommended ? (
              <InlineButton tone="muted" className="text-xs" disabled={applying} onClick={applyRecommended}>
                {t('Use recommended')}
              </InlineButton>
            ) : null}
          </SettingsFooter>
          <EncryptDiskDialog
            profile={profile}
            open={encryptOpen}
            onClose={() => setEncryptOpen(false)}
            onEncrypted={onChange}
          />
        </SettingsSection>
      </Spotlight>
      {profile.location === 'local' ? (
        <SnapshotsSection key={profile.id} profile={profile} onChange={onChange} />
      ) : null}
    </>
  )
}
