/* Settings → Machines: what a running machine nobody uses does — it gives its
   memory back after a few minutes, and stops after the time chosen here. In
   use means a terminal or another ssh session, its browser, an install or a
   sync moving files. Saved at once; running machines follow at once. And
   whether a machine that starts updates its agents to the versions Anclav
   offers. */
import { useState } from 'react'
import { HourglassIcon, MemoryStickIcon, PowerOffIcon, RefreshCwIcon, TimerIcon } from 'lucide-react'

import { api, type AppSettings } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'
import { showError } from '~/shared/ui/error-toast'

type Idle = AppSettings['idle']

const MINUTES = [10, 15, 30, 60, 120, 240]

/** The choices, with the saved time kept even when it is not one of them. */
function minuteOptions(current: number): SelectOption<string>[] {
  const all = MINUTES.includes(current) ? MINUTES : [...MINUTES, current].sort((a, b) => a - b)
  return all.map(n => ({ value: String(n), label: tn(n, { one: '{n} minute', other: '{n} minutes' }) }))
}

export function MachineSettings({ value, updates, onChange }: {
  value: Idle
  /** Agents updated as a machine starts. */
  updates: boolean
  onChange: (s: AppSettings) => void
}) {
  const [now, setNow] = useState(value)
  const save = (change: Partial<Idle>) => {
    const next = { ...now, ...change }
    setNow(next)
    api.setIdle(next).then(s => { setNow(s.idle); onChange(s) }, (e: unknown) => { setNow(now); showError(e) })
  }
  return (
    <SettingsSection title={t('Machines')} icon={<HourglassIcon aria-hidden />}>
      <SettingsRow title={t('Stop unused machines')} icon={<PowerOffIcon />}
        description={t('With no terminal, ssh session, browser, install or sync, a machine stops by itself.')}
        control={<Switch aria-label={t('Stop unused machines')} checked={now.stop}
          onCheckedChange={v => save({ stop: Boolean(v) })} />} />
      {now.stop ? (
        <SettingsRow title={t('Stop after')} icon={<TimerIcon />}
          control={<OptionSelect label={t('Stop after')} className="w-48" value={String(now.stopMinutes)}
            options={minuteOptions(now.stopMinutes)} onChange={v => save({ stopMinutes: Number(v) })} />} />
      ) : null}
      <SettingsRow title={t('Give memory back')} icon={<MemoryStickIcon />}
        description={t('After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.')}
        control={<Switch aria-label={t('Give memory back')} checked={now.giveBackMemory}
          onCheckedChange={v => save({ giveBackMemory: Boolean(v) })} />} />
      <AgentUpdatesRow value={updates} onChange={onChange} />
    </SettingsSection>
  )
}

/** Newer agents installed after each start; off, their rows offer «Update». */
function AgentUpdatesRow({ value, onChange }: { value: boolean; onChange: (s: AppSettings) => void }) {
  const [on, setOn] = useState(value)
  const toggle = (next: boolean) => {
    setOn(next)
    api.setUpdateHarnesses(next).then(onChange, (e: unknown) => { setOn(!next); showError(e) })
  }
  return (
    <SettingsRow title={t('Update AI agents automatically')} icon={<RefreshCwIcon />}
      description={t('When a machine starts, newer AI agents install through its network; one in use waits for the next start.')}
      control={<Switch aria-label={t('Update AI agents automatically')} checked={on}
        onCheckedChange={v => toggle(Boolean(v))} />} />
  )
}
