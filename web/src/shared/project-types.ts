/* A profile's projects as the core sends them (`apps/desktop/src/project_views.rs`,
   `projects.rs`); part of `api-types.ts`. */
import type { CoreErrorData } from './core-error-types'

/** Where a project's sync is: `off` while the machine is stopped, `starting`
 *  until its first cycle. */
export type SyncState = 'off' | 'starting' | 'syncing' | 'synced' | 'error'

/** A folder on the computer kept in sync with `~/work/<name>` in the profile's machine
 *  (`project_views.rs`). */
export type ProjectView = {
  name: string
  hostPath: string
  /** The folder in the machine, `/home/<user>/work/<name>`. */
  guestPath: string
  /** Names skipped besides the usual list. */
  ignore: string[]
  state: SyncState
  /** Changes still to make. */
  pending: number
  /** Files both sides agree on (0 until the first cycle). */
  files: number
  /** Conflict copies, relative to the folder; kept on both sides. The first
   *  few of `conflictCount`: `projectFiles` lists them all. */
  conflicts: string[]
  conflictCount: number
  /** Files kept on the computer because they name its home folder: the first few
   *  of `heldBackCount`. */
  heldBack: string[]
  heldBackCount: number
  /** The machine's own versions of files only this computer gives (git
   *  settings, hooks): kept in the machine, nothing of them here. The first few
   *  of `guestKeptCount`. */
  guestKept: string[]
  guestKeptCount: number
  /** Files the machine changed that tools on the computer run by themselves: they
   *  wait for the person to look and accept. The first few of `toReviewCount`. */
  toReview: string[]
  toReviewCount: number
  /** Paths left out: unreadable, or links that leave the project. */
  notSynced: number
  /** Files the machine changed that come from this computer only (editor
   *  settings): its changes were undone. */
  putBack: number
  /** Why the sync does not run as it should: a code the page words. */
  error?: CoreErrorData
}

/** A folder picked for a new project, and the name it would get (empty when its
 *  name makes none). `addProject` takes the `token`, never the path. */
export type FolderChoice = { token: string; path: string; name: string }

/** A quick-access root folder shown as a pill above the directory picker list. */
export type QuickRoot = { label: string; path: string }

/** One subdirectory returned by `listHostDirs` (`apps/desktop/src/dir_picker.rs`). */
export type HostDirEntry = { name: string; path: string; isGitRepo: boolean }

/** Snapshot of one host folder for the in-app project directory picker. */
export type HostDirListing = {
  current: string
  displayCurrent: string
  parent: string | null
  home: string
  isGitRepo?: boolean
  quickRoots: QuickRoot[]
  entries: HostDirEntry[]
  truncated: boolean
}

/** Every file a project's sync reported. */
export type ProjectFiles = { conflicts: string[]; heldBack: string[]; guestKept: string[]; toReview: string[] }

/** The machine's version of a file waiting for review (`project_review.rs`). */
export type ReviewView = {
  path: string
  /** The version shown: «Accept» applies this one only. */
  hash: string
  size: number
  /** `diff -u` of the file here against the machine's version; `null` when that
   *  version is not text or too long to show. */
  diff: string | null
}

/** A profile's projects after their sync moved. */
export type ProjectsChanged = { id: string; projects: ProjectView[] }

/** A folder of `~/work` in the machine that no project syncs yet
 *  (`machine_projects.rs`): `project` is the name it would sync under. */
export type MachineFolder = { path: string; project: string }

/** What «Save on this computer» does for a folder of the machine: the
 *  project's name, where it moves in the machine when it is elsewhere
 *  (`~/work/<name>`), and the folder on this computer that holds it unless
 *  another is picked (`~/anclav/<profile>`). */
export type SavePlan = { path: string; project: string; movesTo: string | null; place: string }

/** Project and host directory picker commands on `CoreApi`. */
export type ProjectsApi = {
  listProjects(id: string): Promise<ProjectView[]>
  /** Lists subdirectories of a host path for the in-app directory picker. */
  listHostDirs(path?: string | null, showHidden?: boolean): Promise<HostDirListing>
  /** Validates a host folder picked in the in-app browser and mints a token for `addProject`. */
  chooseHostDir(id: string, path: string): Promise<FolderChoice>
  /** Asks for a folder; `null` when the person closed the panel. The name it
   *  suggests is free among the profile's projects. */
  chooseProjectFolder(id: string): Promise<FolderChoice | null>
  /** `folder`: the token `chooseProjectFolder` or `chooseHostDir` gave. An empty `name` takes the folder's. */
  addProject(id: string, folder: string, name: string, ignore: string[]): Promise<ProjectView[]>
  /** Stops syncing; nothing is deleted on either side. */
  removeProject(id: string, name: string): Promise<ProjectView[]>
  /** The project's folder in Finder, or one of the files its sync reported. */
  revealProject(id: string, name: string, file?: string): Promise<void>
  /** Every file the project's sync reported (a view lists only the first few). */
  projectFiles(id: string, name: string): Promise<ProjectFiles>
  /** How the machine's version of a file waiting for review differs from the one here. */
  projectReview(id: string, name: string, path: string): Promise<ReviewView>
  /** Applies the machine's version that was shown (`hash`); the next sync brings it here. */
  projectAccept(id: string, name: string, path: string, hash: string): Promise<void>
  /** The machine's `~/work` folders no project syncs; none while it is stopped. */
  machineFolders(id: string): Promise<MachineFolder[]>
  /** What saving the machine's folder `path` on this computer would do. */
  planMachineProject(id: string, path: string): Promise<SavePlan>
  /** Saves the machine's folder `path` on this computer in `parent` (a token
   *  `chooseHostDir` gave) or the profile's default place; its first sync
   *  brings the machine's files. */
  saveMachineProject(id: string, path: string, parent: string | null): Promise<ProjectView[]>
  /** A profile's projects whenever they or their sync change. */
  onProjects(listener: (change: ProjectsChanged) => void): () => void
}
