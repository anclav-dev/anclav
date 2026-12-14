/* A profile's projects, kept current: loaded when the page opens (a skeleton
   until then), then followed through the core's `projects` events while the
   machine syncs, and replaced by what an add or a remove returned. */
import { useCallback, useEffect, useState } from 'react'

import { api, type ProjectView } from '~/shared/api'
import { useLoad } from '~/shared/lib/use-load'

export function useProjects(id: string) {
  const { state, reload } = useLoad(() => api.listProjects(id), id)
  const [fresh, setFresh] = useState<{ id: string; projects: ProjectView[] } | null>(null)

  useEffect(() => api.onProjects(change => { if (change.id === id) setFresh(change) }), [id])

  const replace = useCallback((projects: ProjectView[]) => setFresh({ id, projects }), [id])
  const projects = fresh?.id === id ? fresh.projects : state.status === 'ready' ? state.value : null
  return { projects, state, reload, replace }
}
