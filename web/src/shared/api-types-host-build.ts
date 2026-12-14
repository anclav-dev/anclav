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

export type HostBuildStatus = {
  enabled: boolean
  mode: HostBuildMode
  projects: HostBuildProject[]
}

export type HostBuildApi = {
  hostBuildStatus(id: string): Promise<HostBuildStatus>
  approveHostBuild(id: string, project: string, digest: string): Promise<HostBuildStatus>
  revokeHostBuild(id: string, project: string): Promise<HostBuildStatus>
}
