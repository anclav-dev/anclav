/* Harness status lookup and 1-click CLI launch/install flow for `ConnectEditorDialog`. */
import { useEffect, useRef, useState } from 'react'

import { runInTerminal } from '~/features/terminal'
import { api, type HarnessRow, type ProfileDetail } from '~/shared/api'
import { buildCliTerminalCommand, type DualModeAgent } from '~/shared/external-apps-store'
import { refreshProfiles, useProfileState } from '~/shared/profiles-store'
import { confirmStartResources, startMachineWithCheck } from '~/shared/start-resources'
import { showError } from '~/shared/ui/error-toast'

type HarnessesState =
  | { id: string; status: 'ready'; rows: HarnessRow[] }
  | { id: string; status: 'error' }

export function useHarnesses(profileId: string, open: boolean): {
  harnesses: HarnessRow[] | null
  harnessesError: boolean
  replaceHarnesses: (rows: HarnessRow[]) => void
  retryHarnesses: () => void
} {
  const [state, setState] = useState<HarnessesState | null>(null)
  const [attempt, setAttempt] = useState(0)
  const unavailable = open && typeof api.harnesses !== 'function'

  useEffect(() => {
    if (!open || unavailable) return
    let live = true
    Promise.resolve(api.harnesses(profileId)).then(
      view => {
        if (!live) return
        if (Array.isArray(view?.harnesses)) setState({ id: profileId, status: 'ready', rows: view.harnesses })
        else setState({ id: profileId, status: 'error' })
      },
      () => { if (live) setState({ id: profileId, status: 'error' }) },
    )
    return () => { live = false }
  }, [open, profileId, attempt, unavailable])

  const current = state?.id === profileId ? state : null
  return {
    harnesses: current?.status === 'ready' ? current.rows : null,
    harnessesError: unavailable || current?.status === 'error',
    replaceHarnesses: rows => setState({ id: profileId, status: 'ready', rows }),
    retryHarnesses: () => { setState(null); setAttempt(n => n + 1) },
  }
}

export function useLaunchCli(
  profile: ProfileDetail,
  open: boolean,
  initialAppId: string | undefined,
  selectedPath: string,
  onHarnessesUpdated: (rows: HarnessRow[]) => void,
  onClose: () => void,
) {
  const liveState = useProfileState(profile.id) ?? profile.state
  const [launchingCli, setLaunchingCli] = useState(false)
  const [installingCli, setInstallingCli] = useState(false)
  const reqRef = useRef(0)

  useEffect(() => {
    reqRef.current += 1
  }, [open, profile.id, initialAppId])

  useEffect(() => () => { reqRef.current += 1 }, [])

  const resetCli = () => {
    setLaunchingCli(false)
    setInstallingCli(false)
  }

  const cancelCli = () => {
    reqRef.current += 1
    setLaunchingCli(false)
    setInstallingCli(false)
  }

  const launchCli = async (agent: DualModeAgent) => {
    if (launchingCli || installingCli) return
    const cmd = buildCliTerminalCommand(agent.cliCommand, selectedPath)
    if (liveState === 'running' || liveState === 'starting') {
      runInTerminal(profile.id, cmd)
      onClose()
      return
    }
    const req = ++reqRef.current
    setLaunchingCli(true)
    try {
      const started = await startMachineWithCheck(profile.id)
      if (req !== reqRef.current) return
      if (started) {
        runInTerminal(profile.id, cmd)
        onClose()
      }
    } catch (e: unknown) {
      if (req === reqRef.current) showError(e)
    } finally {
      if (req === reqRef.current) setLaunchingCli(false)
    }
  }

  const installAndLaunchCli = async (agent: DualModeAgent) => {
    if (launchingCli || installingCli) return
    const req = ++reqRef.current
    setInstallingCli(true)
    try {
      if (liveState !== 'running' && liveState !== 'starting') {
        const ok = await confirmStartResources(profile.id)
        if (req !== reqRef.current || !ok) return
      }
      const updated = await api.changeHarness(profile.id, agent.harnessId, 'install')
      if (req !== reqRef.current) return
      if (Array.isArray(updated?.harnesses)) onHarnessesUpdated(updated.harnesses)
      refreshProfiles()
      const installed = updated?.harnesses?.find(h => h.id === agent.harnessId)?.installed ?? null
      if (installed !== null) {
        const cmd = buildCliTerminalCommand(agent.cliCommand, selectedPath)
        runInTerminal(profile.id, cmd)
        onClose()
      }
    } catch (e: unknown) {
      if (req === reqRef.current) showError(e)
    } finally {
      if (req === reqRef.current) setInstallingCli(false)
    }
  }

  return { launchingCli, installingCli, resetCli, cancelCli, launchCli, installAndLaunchCli }
}
