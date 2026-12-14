/* In-memory user templates for browser preview mode (`VITE_PREVIEW=1` / `npm run dev`). */
import type { ProfileTemplateView, SaveTemplateInput, TemplatesApi } from './api-types-templates'
import { CoreError } from './core-errors'

const TEMPLATE_NAME_MAX = 40
const TEMPLATES_MAX = 32

let templates: ProfileTemplateView[] = []
let seq = 1

export function previewTemplatesApi(delay: <T>(value: T) => Promise<T>): TemplatesApi {
  return {
    listTemplates: () => delay([...templates]),
    async saveTemplate(input: SaveTemplateInput) {
      const name = input.name.trim()
      if (!name) throw new CoreError({ kind: 'invalid', code: 'templateValue', params: { why: 'empty' }, field: 'name' })
      if ([...name].length > TEMPLATE_NAME_MAX) {
        throw new CoreError({ kind: 'invalid', code: 'templateValue', params: { why: 'tooLong', max: String(TEMPLATE_NAME_MAX) }, field: 'name' })
      }
      if (templates.length >= TEMPLATES_MAX) {
        throw new CoreError({ kind: 'invalid', code: 'templateValue', params: { why: 'tooMany', max: String(TEMPLATES_MAX) } })
      }
      if (templates.some(t => t.name.toLowerCase() === name.toLowerCase())) {
        throw new CoreError({ kind: 'exists', code: 'templateExists', params: { name }, field: 'name' })
      }
      const created: ProfileTemplateView = {
        id: `tpl${String(seq++).padStart(9, '0')}`,
        name,
        ...(input.serverId ? { serverId: input.serverId } : {}),
        encrypted: Boolean(input.encrypted),
        exitKind: input.exitKind,
        ...(input.savedProxyId ? { savedProxyId: input.savedProxyId } : {}),
        resources: input.resources,
        browserEnabled: input.browserEnabled,
        ...(input.browserOs ? { browserOs: input.browserOs } : {}),
        browserMatchDevice: input.browserMatchDevice,
        personaEnabled: input.personaEnabled,
        agentsEnabled: input.agentsEnabled,
        vaultEnabled: Boolean(input.vaultEnabled),
      }
      templates = [...templates, created]
      return delay(created)
    },
    async deleteTemplate(id: string) {
      if (!templates.some(t => t.id === id)) {
        throw new CoreError({ kind: 'notFound', code: 'templateNotFound' })
      }
      templates = templates.filter(t => t.id !== id)
      return delay(undefined)
    },
  }
}
