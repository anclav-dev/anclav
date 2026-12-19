/* Shared fixtures and helpers for `new-profile-dialog*.test.ts`. */
import { act, fireEvent, screen, userPress } from './render.ts'
import {
  api, type AppSettings, type CpuModelOption, type DrawnDevice,
  type SavedProxyView, type ServerView,
} from '../src/shared/api.ts'

export const DRAWN_A: DrawnDevice = {
  device: { hostname: 'debian-4f1c', user: 'sam' },
  resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
  view: {
    hostname: 'debian-4f1c', user: 'sam', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
    mac: '52:54:00:3a:91:7e', machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d', diskSerial: 'a3f9c2d17e5b40c8961f',
  },
  hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
  sizes: {
    maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
    minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
  },
  maxCores: 10, maxMemoryMib: 16384,
}

export const DRAWN_B: DrawnDevice = {
  ...DRAWN_A,
  device: { hostname: 'vm-9b2e', user: 'admin' },
  view: { ...DRAWN_A.view, hostname: 'vm-9b2e', user: 'admin', timezone: 'Europe/Berlin' },
}

export const CPUS: CpuModelOption[] = [
  { key: 'neoverse-n1', name: 'Neoverse-N1', seenIn: 'AWS Graviton2', midr: '0x413fd0c1' },
  { key: 'cortex-a76', name: 'Cortex-A76', seenIn: 'Raspberry Pi 5', midr: '0x414fd0b1' },
]

export const PROXY: SavedProxyView = {
  id: 'px-1', name: 'Frankfurt Residential', kind: 'socks5', endpoint: 'de-fra.example:1080',
  hasPassword: true, names: 'proxy', profileCount: 0, profiles: [],
}

export function sampleServer(id: string, name: string, gocryptfs: boolean): ServerView {
  return {
    id, name, host: `${id}.example`, port: 22, user: 'ops', isRoot: false, profiles: [],
    ownKey: 'id_ed25519', publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: {
      state: 'checked', hop: null, reason: null,
      facts: {
        os: 'Linux', machine: 'x86_64', kernel: '6.12.48', kvm: 'usable',
        freeGib: 120, systemdUser: true, gocryptfs, swap: false, part: '0.1.0',
      },
      problems: [],
    },
    usable: true, installable: true,
  }
}

export async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const item = await screen.findByRole('option', { name: optionName })
  await userPress(item)
}

export const SETTINGS_WITH_BROWSER: AppSettings = {
  image: { id: 'debian-13', kernel: 'Linux 6.12', built: '2026-12-12', sizeMib: 2048, outdated: false, hasBrowser: true },
  oldImages: { count: 0, bytes: 0, removeOnImport: true },
  idle: { stop: true, stopMinutes: 30, giveBackMemory: true, browserSleep: true, browserSleepMinutes: 10, tabDiscard: true, tabDiscardMinutes: 15, batteryShorterIdle: true, batteryStopMinutes: 10, lowBatteryStopPercent: 0 },
  updateHarnesses: true, menuBarIcon: true, toolAskAlert: 'notify',
  ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: '' },
  privacy: { keepDays: 7, usedMib: 0, fileMib: 5, stripUploadMetadata: false },
  about: { version: '0.1.0', build: 'test' },
}

type SavedApi = Pick<
  typeof api,
  | 'drawDevice' | 'listServers' | 'listProxies' | 'listTemplates' | 'saveTemplate' | 'deleteTemplate'
  | 'cpuModels' | 'appSettings' | 'createProfile' | 'bindSavedProxy' | 'setBrowserInstalled'
  | 'changeBrowser' | 'matchBrowserDevice' | 'updateDevice' | 'listProfiles' | 'listFolders'
  | 'changeHarness' | 'startMachine' | 'checkStartResources'
>

const saved: SavedApi = {
  drawDevice: api.drawDevice, listServers: api.listServers, listProxies: api.listProxies,
  listTemplates: api.listTemplates, saveTemplate: api.saveTemplate, deleteTemplate: api.deleteTemplate,
  cpuModels: api.cpuModels, appSettings: api.appSettings, createProfile: api.createProfile,
  bindSavedProxy: api.bindSavedProxy, setBrowserInstalled: api.setBrowserInstalled,
  changeBrowser: api.changeBrowser, matchBrowserDevice: api.matchBrowserDevice,
  updateDevice: api.updateDevice, listProfiles: api.listProfiles, listFolders: api.listFolders,
  changeHarness: api.changeHarness, startMachine: api.startMachine, checkStartResources: api.checkStartResources,
}

export function setupNewProfileDefaults() {
  api.drawDevice = async () => DRAWN_A
  api.listServers = async () => []
  api.listProxies = async () => [PROXY]
  api.listTemplates = async () => []
  api.cpuModels = async () => CPUS
  api.appSettings = async () => SETTINGS_WITH_BROWSER
  api.listProfiles = async () => []
  api.listFolders = async () => []
  api.setBrowserInstalled = async () => ({} as Awaited<ReturnType<typeof api.setBrowserInstalled>>)
  api.startMachine = async () => {}
  api.checkStartResources = async () => ({ ok: true, warnings: [] })
}

export function restoreNewProfileApi() {
  Object.assign(api, saved)
}
