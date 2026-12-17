/* Sample host-build bridge state for browser preview (`api-preview.ts`). */
import type {
  HostBuildApi, HostBuildLast, HostBuildMode, HostBuildProject, HostBuildStatus, ProfileDetail,
} from './api-types'

const SAMPLE_DIGEST_A = '4f8a1c9e2b7d03f6a5e18c9b4d2a7f3e0c6b1a9d8e5f2c4a7b3d9e1f0a2c8b4e'
const SAMPLE_DIGEST_B = '9c3e7b1a5d8f02e4b6c9a1d3f5e7092b4c6a8d0e2f4b6c8a0d2e4f6a8b0c2d4e'

const profileModes = new Map<string, HostBuildMode>([['client-a', 'restricted']])

const sampleProjects: Record<string, HostBuildProject[]> = {
  'client-a': [
    { name: 'app', state: 'approved', digest: SAMPLE_DIGEST_A, approvedAt: 1_733_976_309, changedScripts: [] },
    { name: 'site', state: 'needsApproval', digest: SAMPLE_DIGEST_B, changedScripts: ['package.json', 'build.rs'] },
    { name: 'docs', state: 'none', changedScripts: [] },
  ],
  personal: [
    { name: 'dotfiles', state: 'none', changedScripts: [] },
  ],
  scratch: [],
}

const SAMPLE_BUILD_AGE_S = 4 * 60

/** The last build per profile, relative to when the preview loaded. */
const sampleLastBuilds: Record<string, HostBuildLast> = {
  'client-a': {
    project: 'site',
    finishedAt: Math.floor(Date.now() / 1000) - SAMPLE_BUILD_AGE_S,
    result: 'needsApproval',
  },
}

function lastOf(id: string): HostBuildLast | null {
  const last = sampleLastBuilds[id]
  return last ? { ...last } : null
}

export function previewHostBuildMode(id: string): HostBuildMode {
  return profileModes.get(id) ?? 'off'
}

export function isHostBuildEnabled(id: string): boolean {
  return previewHostBuildMode(id) !== 'off'
}

export function setPreviewHostBuildMode(id: string, mode: HostBuildMode): void {
  if (mode === 'off') profileModes.delete(id)
  else profileModes.set(id, mode)
}

function statusOf(id: string): HostBuildStatus {
  const mode = previewHostBuildMode(id)
  const projects = mode === 'restricted'
    ? (sampleProjects[id] ?? []).map(p => ({ ...p, changedScripts: [...p.changedScripts] }))
    : []
  return { enabled: mode !== 'off', mode, projects, lastBuild: lastOf(id) }
}

export function previewHostBuildApi(
  later: <T>(value: T) => Promise<T>,
  found: (id: string) => Promise<ProfileDetail>,
): HostBuildApi & {
  setHostBuildEnabled(id: string, enabled: boolean): Promise<ProfileDetail>
  setHostBuildMode(id: string, mode: HostBuildMode, restart?: boolean): Promise<ProfileDetail>
} {
  return {
    setHostBuildEnabled(id, enabled) {
      setPreviewHostBuildMode(id, enabled ? 'restricted' : 'off')
      return found(id)
    },
    setHostBuildMode(id, mode) {
      setPreviewHostBuildMode(id, mode)
      return found(id)
    },
    hostBuildStatus: id => later(statusOf(id)),
    hostBuildLast: id => later(lastOf(id)),
    approveHostBuild(id, project, digest) {
      const list = sampleProjects[id]
      if (list) {
        sampleProjects[id] = list.map(p => (p.name === project
          ? { ...p, state: 'approved', digest, approvedAt: Math.floor(Date.now() / 1000), changedScripts: [] }
          : p))
      }
      return later(statusOf(id))
    },
    revokeHostBuild(id, project) {
      const list = sampleProjects[id]
      if (list) {
        sampleProjects[id] = list.map(p => (p.name === project
          ? { ...p, state: 'needsApproval', approvedAt: undefined, changedScripts: ['Cargo.toml', 'build.rs'] }
          : p))
      }
      return later(statusOf(id))
    },
  }
}
