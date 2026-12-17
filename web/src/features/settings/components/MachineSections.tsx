/* Settings → Machines: smart activity-based idle auto-stop (ADR 0033) — tracks
   real network, CPU, terminal/SSH I/O, file sync, and installs; gives memory
   back after a few idle minutes, sleeps idle browsers, unloads inactive tabs,
   and applies laptop battery power rules to local microVMs. Saved at once;
   running microVMs follow at once. Also controls automatic AI agent updates on
   machine start. */
import { useState } from 'react'
import {
  AppWindowIcon, HourglassIcon, MemoryStickIcon, MoonIcon, PowerOffIcon, RefreshCwIcon, TimerIcon,
} from 'lucide-react'

import { api, type AppSettings } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { showError } from '~/shared/ui/error-toast'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'

import { PowerSettingsSection } from './PowerSettingsSection'

type Idle = AppSettings['idle']

const STOP_MINUTES = [10, 15, 30, 60, 120, 240]
const BROWSER_SLEEP_MINUTES = [5, 10, 15, 30, 60]
const TAB_DISCARD_MINUTES = [10, 15, 30, 60]

/** The choices, with the saved time kept even when it is not one of them. */
function minuteOptions(current: number, choices: readonly number[]): SelectOption<string>[] {
  const all = choices.includes(current) ? [...choices] : [...choices, current].sort((a, b) => a - b)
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
    const prev = now
    const next = { ...prev, ...change }
    setNow(next)
    api.setIdle(next).then(s => { setNow(s.idle); onChange(s) }, (e: unknown) => { setNow(prev); showError(e) })
  }
  return (
    <>
      <SettingsSection title={t('Machines')} icon={<HourglassIcon aria-hidden />}>
        <SettingsRow title={t('Stop unused machines')} icon={<PowerOffIcon />}
          description={t('Stops machines automatically after inactivity. Tracks real network, CPU, terminal and SSH I/O, file sync, and installs — idle open terminals or background IDE connections do not keep a machine awake.')}
          control={<Switch aria-label={t('Stop unused machines')} checked={now.stop}
            onCheckedChange={v => save({ stop: Boolean(v) })} />} />
        {now.stop ? (
          <SettingsRow title={t('Stop after')} icon={<TimerIcon />}
            control={<OptionSelect label={t('Stop after')} className="w-48" value={String(now.stopMinutes)}
              options={minuteOptions(now.stopMinutes, STOP_MINUTES)}
              onChange={v => save({ stopMinutes: Number(v) })} />} />
        ) : null}
        <SettingsRow title={t('Give memory back')} icon={<MemoryStickIcon />}
          description={t('After a few minutes unused a machine returns the memory it holds for nothing; the next browser start takes a moment longer.')}
          control={<Switch aria-label={t('Give memory back')} checked={now.giveBackMemory}
            onCheckedChange={v => save({ giveBackMemory: Boolean(v) })} />} />
        <SettingsRow title={t('Sleep idle browser')} icon={<MoonIcon />}
          description={t('Closes the profile browser after its window is closed for the chosen time. Tabs restore next time; works on Direct VPS too.')}
          control={<Switch aria-label={t('Sleep idle browser')} checked={now.browserSleep}
            onCheckedChange={v => save({ browserSleep: Boolean(v) })} />} />
        {now.browserSleep ? (
          <SettingsRow title={t('Sleep browser after')} icon={<TimerIcon />}
            control={<OptionSelect label={t('Sleep browser after')} className="w-48" value={String(now.browserSleepMinutes)}
              options={minuteOptions(now.browserSleepMinutes, BROWSER_SLEEP_MINUTES)}
              onChange={v => save({ browserSleepMinutes: Number(v) })} />} />
        ) : null}
        <SettingsRow title={t('Unload inactive tabs')} icon={<AppWindowIcon />}
          description={t('Unloads background tabs to save memory. Skips pinned, audible, and active call tabs; sleeping tabs show a subtle dashed ring.')}
          control={<Switch aria-label={t('Unload inactive tabs')} checked={now.tabDiscard}
            onCheckedChange={v => save({ tabDiscard: Boolean(v) })} />} />
        {now.tabDiscard ? (
          <SettingsRow title={t('Unload tabs after')} icon={<TimerIcon />}
            control={<OptionSelect label={t('Unload tabs after')} className="w-48" value={String(now.tabDiscardMinutes)}
              options={minuteOptions(now.tabDiscardMinutes, TAB_DISCARD_MINUTES)}
              onChange={v => save({ tabDiscardMinutes: Number(v) })} />} />
        ) : null}
        <AgentUpdatesRow value={updates} onChange={onChange} />
      </SettingsSection>
      <PowerSettingsSection value={now} onSave={save} />
    </>
  )
}

/** Newer agents installed after a start and while the machine runs, never
 *  during a session; off, their rows offer «Update». */
function AgentUpdatesRow({ value, onChange }: { value: boolean; onChange: (s: AppSettings) => void }) {
  const [on, setOn] = useState(value)
  const toggle = (next: boolean) => {
    setOn(next)
    api.setUpdateHarnesses(next).then(onChange, (e: unknown) => { setOn(!next); showError(e) })
  }
  return (
    <SettingsRow title={t('Update AI agents automatically')} icon={<RefreshCwIcon />}
      description={t('Newer AI agents install through the machine\'s network when it starts and while it runs, never while a session uses them. New versions come with app updates.')}
      control={<Switch aria-label={t('Update AI agents automatically')} checked={on}
        onCheckedChange={v => toggle(Boolean(v))} />} />
  )
}
