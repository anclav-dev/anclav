/* Shared samples for the «Computer bridge» tests
   (`host-build.test.ts`, `host-build-status.test.ts`, `computer-tools.test.ts`). */
import type {
  ComputerToolsStatus, HostBuildLast, HostBuildProject, HostBuildStatus, ProfileDetail,
} from '../src/shared/api.ts'

export const DIGEST_A = '1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef'
export const DIGEST_B = 'fedcba0987654321fedcba0987654321fedcba0987654321fedcba0987654321'

export function sampleStatus(
  mode: HostBuildStatus['mode'],
  projects: HostBuildProject[] = [],
  lastBuild: HostBuildLast | null = null,
): HostBuildStatus {
  return { enabled: mode !== 'off', mode, projects, lastBuild }
}

export function sampleLast(result: HostBuildLast['result'], project = 'app', agoS = 300): HostBuildLast {
  return { project, finishedAt: Math.floor(Date.now() / 1000) - agoS, result }
}

export function sampleTools(overrides: Partial<ComputerToolsStatus> = {}): ComputerToolsStatus {
  return {
    cage: 'seatbelt',
    scannedAt: 1_700_000_000,
    sets: [
      {
        id: 'apple',
        tools: [
          { id: 'apple/xcodebuild', name: 'xcodebuild', kind: 'program', version: '16.2', path: '/usr/bin/xcodebuild', enabled: true, grant: 'always' },
          { id: 'apple/macOS SDK', name: 'macOS SDK', kind: 'sdk', version: '15.2', path: '/sdk/MacOSX.sdk', enabled: false, grant: 'ask' },
        ],
      },
      {
        id: 'blender',
        tools: [
          { id: 'blender/Blender', name: 'Blender', kind: 'program', version: '4.3.2', path: '/Applications/Blender.app', enabled: false, grant: 'ask' },
        ],
      },
    ],
    ...overrides,
  }
}

export function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  const mode = overrides.hostBuildMode ?? (overrides.hostBuildEnabled ? 'restricted' : 'off')
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    sshAlias: 'anclav-work',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: mode !== 'off',
    hostBuildMode: mode,
    exitPin: { mode: 'off' },
    components: [],
    stale: false,
    exitChanged: false,
    outdated: false,
    device: {
      hostname: 'debian-1a2b',
      user: 'dev',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef',
      diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 8192,
      minDiskMib: 8192,
      comfortableDiskMib: 65536,
      maxDiskMib: 131072,
    },
    ...overrides,
  }
}

