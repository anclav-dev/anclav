/* Wire shapes for user-saved profile templates (`apps/desktop/src/templates.rs`). */
import type { BrowserOs } from './browser-types'

export type TemplateExitKind = 'none' | 'system' | 'tor' | 'saved'

export type TemplateResources = { cores: number; memoryMib: number; diskMib: number }

export type ProfileTemplateView = {
  id: string
  name: string
  serverId?: string
  encrypted: boolean
  exitKind: TemplateExitKind
  savedProxyId?: string
  resources: TemplateResources
  browserEnabled: boolean
  browserOs?: BrowserOs
  browserMatchDevice: boolean
  personaEnabled: boolean
  agentsEnabled: boolean
  vaultEnabled?: boolean
}

export type SaveTemplateInput = {
  name: string
  serverId?: string | null
  encrypted: boolean
  exitKind: TemplateExitKind
  savedProxyId?: string | null
  resources: TemplateResources
  browserEnabled: boolean
  browserOs?: BrowserOs | null
  browserMatchDevice: boolean
  personaEnabled: boolean
  agentsEnabled: boolean
  vaultEnabled?: boolean
}

export type TemplatesApi = {
  listTemplates(): Promise<ProfileTemplateView[]>
  saveTemplate(template: SaveTemplateInput): Promise<ProfileTemplateView>
  deleteTemplate(id: string): Promise<void>
}
