/* The harnesses, the providers' keys and the person's own endpoints and variables
   as the core shows them (apps/desktop/src/harnesses.rs, endpoints.rs); part of
   `api-types.ts`. */
import type { CoreErrorData } from './core-error-types'

/** Default execution permission level for a harness inside its isolated VM. */
export type PermissionMode = 'ask' | 'auto' | 'full-access'

/** A harness Anclav installs in the machine (ADR 0011). */
export type HarnessRow = {
  id: string
  title: string
  /** The version Anclav installs. */
  version: string
  installed: string | null
  outdated: boolean
  /** What the app's catalog says of the installed version: a newer one installs
   *  now, it is the newest this app carries (a newer one comes with the app), or
   *  the two cannot be ordered. Null when not installed. */
  update: HarnessUpdate | null
  /** Whether this harness's current catalog version is cached on the host. */
  cached?: boolean
  /** The ids of the providers whose keys it reads (none: it only signs in),
   *  and whether it signs in instead. */
  providers: string[]
  signsIn: boolean
  /** What signs in to its account in the terminal, optional SSH-safe headless
   *  command, and whether the machine can tell that it did. */
  login: string
  headlessLogin: string | null
  tellsSignIn: boolean
  /** Default permission mode inside the isolated VM. */
  permissionMode: PermissionMode
  /** Why its last automatic update failed, until it installs. */
  updateFailed: CoreErrorData | null
  /** Whether it can have several accounts in this profile (ADR 0037). */
  accountsApart?: boolean
  /** Its accounts by the person's names and the one in use; null while it has
   *  only the one in the tool's own place. */
  accounts?: HarnessAccountSet | null
}

/** A harness's several accounts in a profile (ADR 0037): the person's names,
 *  the numbers the core knows them by, and the one new sessions use. */
export type HarnessAccountSet = { slots: { id: number; name: string }[]; active: number }

/** A change of a harness's accounts: another one (with the name of the one
 *  signed in now, the first time), the one in use, a name, or a sign-out of
 *  the one in use or of all. */
export type HarnessAccountChange =
  | { do: 'add'; first: string; name: string }
  | { do: 'switch'; slot: number }
  | { do: 'rename'; slot: number; name: string }
  | { do: 'leave'; all: boolean }

export type HarnessUpdate = 'available' | 'latest' | 'unknown'

export type ProviderRow = { id: string; title: string; hasKey: boolean }

/** Which saved provider secret to copy directly onto the OS clipboard (auto-clears after 30s). */
export type ProviderSecretTarget =
  | { kind: 'provider'; provider: string }
  | { kind: 'variable'; name: string }
  | { kind: 'endpoint'; name: string }

/** A harness the running machine found signed in (ADR 0010): the account's
 *  email or name and its plan, when the tool keeps them; never a token. */
export type HarnessAccount = { id: string; who: string | null; plan: string | null }

/** Outcome of asking the machine which harnesses are signed in. */
export type HarnessAccountsView = {
  stopped: boolean
  accounts: HarnessAccount[]
  unreadable: string[]
}

/** Where an endpoint is and what API it speaks (ADR 0016). */
export type EndpointKind =
  | 'openai-compatible'
  | 'anthropic-compatible'
  | 'gemini-compatible'
  | 'openrouter'
  | 'local'
  | 'lan'

/** A validated custom HTTP header attached to an endpoint. */
export type EndpointHeaderRow = { name: string; value: string }

/** One of the person's own model endpoints. */
export type EndpointRow = {
  name: string
  kind: EndpointKind
  url: string
  models: string[]
  headers?: EndpointHeaderRow[]
  hasKey: boolean
  /** The one address and port of this computer or its network it opens. */
  opens: string | null
  /** What refuses its host: a preset's harness id, or `list`. */
  blocked: string | null
}

/** A profile's harnesses after its automatic updates (`onHarnesses`). */
export type HarnessesChanged = { id: string; view: HarnessesView }

export type HarnessesView = {
  harnesses: HarnessRow[]
  providers: ProviderRow[]
  endpoints: EndpointRow[]
  /** The endpoint Claude Code uses in place of Anthropic. */
  claudeCode: string | null
  /** The names of the person's own secret variables. */
  variables: string[]
}

/** A new endpoint as the add dialog has it. */
export type EndpointDraft = {
  name: string
  kind: EndpointKind
  url: string
  models: string[]
  key: string | null
  headers?: EndpointHeaderRow[]
}

/** Where an imported host config lands inside the chosen profile. */
export type HostConfigDestination = 'provider-key' | 'own-model' | 'secret-variable'

/** Redacted preview of a custom provider config found on this computer. Never carries raw API keys. */
export type DiscoveredHostConfig = {
  id: string
  source: string
  harness: string
  label: string
  destination?: HostConfigDestination
  kind: EndpointKind | null
  baseUrl: string | null
  models: string[]
  hasApiKey: boolean
  hints: string[]
}

/** Result of copying selected local provider configs into one chosen profile's vault. */
export type ImportHostConfigsResult = {
  view: HarnessesView
  imported: number
  skipped: number
}

/** What the page asks of a harness; `install` also updates. */
export type HarnessAction = 'install' | 'remove' | 'key' | 'sign-in'


/** How a harness install in the machine stands while it runs: the download's
 *  bytes (with its size when the server gave one), then the steps after it. */
export type InstallProgress = { package: string } & (
  | { step: 'downloading'; done: number; total: number | null }
  | { step: 'from_cache'; done: number; total: number }
  | { step: 'verifying' | 'unpacking' | 'linking' }
)

/** What the core does with harnesses, keys, endpoints and variables (part of `CoreApi`). */
export type HarnessesApi = {
  harnesses(id: string): Promise<HarnessesView>
  /** Installs need the machine running and take a while (a download through the exit). */
  changeHarness(id: string, harness: string, action: HarnessAction): Promise<HarnessesView>
  /** Sets a harness's default permission mode inside this profile's isolated VM. */
  setHarnessPermissionMode(id: string, harness: string, mode: PermissionMode): Promise<HarnessesView>
  /** Keeps a provider's key in the Keychain (`null` forgets it). */
  setProviderKey(id: string, provider: string, key: string | null): Promise<HarnessesView>
  /** Copies a saved provider key, secret variable, or endpoint key onto the OS clipboard (auto-clears). */
  copyProviderSecret(id: string, target: ProviderSecretTarget): Promise<void>
  /** The harnesses signed in to, as the running machine tells (`stopped: true`
   *  while the machine is stopped). */
  harnessAccounts(id: string): Promise<HarnessAccountsView>
  /** Signs a harness out in the running machine; who is signed in then. */
  harnessSignOut(id: string, harness: string): Promise<HarnessAccountsView>
  /** Changes a harness's several accounts in the running machine (ADR 0037). */
  changeHarnessAccounts(id: string, harness: string, change: HarnessAccountChange): Promise<HarnessesView>
  addEndpoint(id: string, e: EndpointDraft): Promise<HarnessesView>
  removeEndpoint(id: string, name: string): Promise<HarnessesView>
  /** Keeps an endpoint's key in the Keychain (`null` forgets it). */
  setEndpointKey(id: string, name: string, key: string | null): Promise<HarnessesView>
  setEndpointModels(id: string, name: string, models: string[]): Promise<HarnessesView>
  /** What an endpoint offers, asked by the machine (started first): a kept one
   *  by name, or a draft with its key. */
  fetchModels(id: string, e: EndpointDraft | { name: string }): Promise<string[]>
  /** What Claude Code uses: Anthropic (`null`) or an endpoint. */
  setClaudeCodeEndpoint(id: string, name: string | null): Promise<HarnessesView>
  /** Keeps one of the person's own secret variables (`null` forgets it). */
  setVariable(id: string, name: string, value: string | null): Promise<HarnessesView>
  /** Opt-in read-only scan of local provider configs on this computer (redacted preview only). */
  discoverHostProviderConfigs(harness?: string): Promise<DiscoveredHostConfig[]>
  /** Copies ONLY the selected local provider configs into `id`'s vault on the backend. */
  importHostProviderConfigs(id: string, selectedIds: string[]): Promise<ImportHostConfigsResult>
}
