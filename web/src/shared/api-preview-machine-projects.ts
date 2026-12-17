/* Sample folders that live only in the machine, for the preview
   (`api-preview-projects.ts`): `~/work` of a running sample machine holds a
   few folders no project syncs; saving one binds it and shows its first copy
   for a moment. Never used by the app with its core. */
import type { CoreApi, ProfileState, SavePlan } from './api-types'
import { CoreError } from './core-errors'

type MachineApi = Pick<CoreApi, 'machineFolders' | 'planMachineProject' | 'saveMachineProject'>

const HOMES: Record<string, string> = { 'client-a': '/home/admin', personal: '/home/sam', scratch: '/home/debian' }

/** Folders of `~/work` in each sample machine that no project syncs. */
const onlyInMachine: Record<string, string[]> = {
  'client-a': ['landing-page', 'scraper experiments'],
  personal: [],
  scratch: [],
}

function home(id: string): string {
  return HOMES[id] ?? '/home/debian'
}

function spelled(name: string): string {
  return name.replace(/[^A-Za-z0-9._-]+/g, '-').replace(/^[.-]+/, '') || 'project'
}

function planOf(id: string, path: string): SavePlan {
  const work = `${home(id)}/work`
  const name = path.split('/').pop() ?? ''
  const project = spelled(name)
  const atWork = path === `${work}/${name}`
  return { path, project, movesTo: atWork ? null : `~/work/${project}`, place: `~/anclav/${id}` }
}

export function previewMachineProjectsApi(
  stateOf: (id: string) => ProfileState,
  later: <T>(value: T) => Promise<T>,
  /** Binds a sample project in `parent` (a picked folder's token, or the
   *  default place) whose first copy runs for a moment. */
  bind: (id: string, name: string, parent: string | null) => ReturnType<CoreApi['saveMachineProject']>,
): MachineApi {
  return {
    machineFolders(id) {
      if (stateOf(id) !== 'running') return later([])
      const work = `${home(id)}/work`
      return later((onlyInMachine[id] ?? []).map(name => ({ path: `${work}/${name}`, project: spelled(name) })))
    },
    planMachineProject(id, path) {
      if (stateOf(id) !== 'running') return Promise.reject(new CoreError({ kind: 'notRunning', code: 'notRunning', params: { id } }))
      return later(planOf(id, path))
    },
    saveMachineProject(id, path, parent) {
      const plan = planOf(id, path)
      const name = path.split('/').pop() ?? ''
      onlyInMachine[id] = (onlyInMachine[id] ?? []).filter(n => n !== name)
      return bind(id, plan.project, parent)
    },
  }
}
