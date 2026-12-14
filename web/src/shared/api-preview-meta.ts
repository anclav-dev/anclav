/* Preview-mode helpers for profile notes/tags (`setProfileMeta`) and 1-click cloning (`cloneProfile`). */
import type { ProfileDetail, ProfileSummary } from './api-types'
import { CoreError } from './core-errors'

const NOTES: Record<string, string> = {}

export function previewNotesOf(id: string): string | undefined {
  return NOTES[id]
}

export function previewMetaApi(ctx: {
  getProfiles: () => ProfileSummary[]
  setProfiles: (next: ProfileSummary[]) => void
  isRemote: (id: string) => boolean
  found: (id: string) => Promise<ProfileDetail>
  later: <T>(value: T) => Promise<T>
}) {
  return {
    setProfileMeta(id: string, notes: string | null, tags: string[]): Promise<ProfileDetail> {
      const cleanNotes = notes?.trim()
      if (cleanNotes) NOTES[id] = cleanNotes
      else delete NOTES[id]
      const cleanTags = [...new Set(tags.map(v => v.trim().toLowerCase()).filter(Boolean))]
      ctx.setProfiles(ctx.getProfiles().map(p => (p.id === id ? { ...p, tags: cleanTags.length ? cleanTags : undefined } : p)))
      return ctx.found(id)
    },
    cloneProfile(id: string, name?: string | null): Promise<ProfileSummary> {
      const profiles = ctx.getProfiles()
      const src = profiles.find(p => p.id === id)
      if (!src) return Promise.reject(new CoreError({ kind: 'notFound', code: 'profileNotFound' }))
      if (src.state === 'running') return Promise.reject(new CoreError({ kind: 'running', code: 'running' }))
      if (ctx.isRemote(id)) return Promise.reject(new CoreError({ kind: 'failed', code: 'onServer' }))
      const cloneName = name?.trim() || `${src.name} copy`
      const cloneId = `${src.id}-copy-${profiles.length + 1}`
      const created: ProfileSummary = { ...src, id: cloneId, name: cloneName, state: 'stopped', projects: 0 }
      if (NOTES[id]) NOTES[cloneId] = NOTES[id]
      ctx.setProfiles([...profiles, created])
      return ctx.later(created)
    },
  }
}
