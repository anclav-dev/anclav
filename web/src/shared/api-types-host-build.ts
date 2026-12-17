/* Types for the opt-in host build bridge (ADR 0030; `apps/desktop/src/host_build.rs`). */

export type HostBuildMode = 'off' | 'restricted' | 'full'

export type HostBuildProjectState = 'none' | 'approved' | 'needsApproval' | 'unreadable'

export type HostBuildProject = {
  name: string
  state: HostBuildProjectState
  digest?: string
  approvedAt?: number
  changedScripts: string[]
}

/** How the last build ended (`anclav_vmm_protocol::HostBuildResult`). */
export type HostBuildResult = 'succeeded' | 'failed' | 'needsApproval' | 'refused' | 'olderImage'

/** The machine's last build: which project, when (Unix seconds), how it ended. */
export type HostBuildLast = {
  project: string
  finishedAt: number
  result: HostBuildResult
}

export type HostBuildStatus = {
  enabled: boolean
  mode: HostBuildMode
  /** Scanned only in `restricted` mode (the one that asks for approval); empty otherwise. */
  projects: HostBuildProject[]
  lastBuild: HostBuildLast | null
}

export type HostBuildApi = {
  hostBuildStatus(id: string): Promise<HostBuildStatus>
  /** The light poll: only the last build, without scanning project folders. */
  hostBuildLast(id: string): Promise<HostBuildLast | null>
  approveHostBuild(id: string, project: string, digest: string): Promise<HostBuildStatus>
  revokeHostBuild(id: string, project: string): Promise<HostBuildStatus>
}
