/* The core's errors as it sends them (`apps/desktop/src/error.rs`): a kind, a
   code the page words (`core-errors.ts`), the values the words need and the
   field a refused value was typed into. */
export type CoreErrorKind =
  | 'notFound' | 'exists' | 'invalid' | 'running' | 'notRunning' | 'diskShrink' | 'noImage' | 'outdated' | 'offline'
  | 'locked' | 'failed'

/** What happened (`apps/desktop/src/error_code.rs` `Code`); the page words it
 *  (`shared/core-errors.ts`) with the values in `params`. */
export type CoreErrorCode =
  | 'failed' | 'internal' | 'profileNotFound' | 'profileExists' | 'nameEmpty' | 'nameTooLong' | 'nameControl' | 'profileMeta'
  | 'hostname' | 'user' | 'reservedUser' | 'timezone' | 'locale' | 'cores' | 'memory' | 'disk' | 'diskShrink'
  | 'unknownCpu' | 'midr' | 'midrApple' | 'running' | 'notRunning' | 'busy' | 'noImage' | 'noBrowser' | 'imageOutdated'
  | 'imageRelease'
  | 'browserNotInstalled' | 'browserAfterRestart'
  | 'machineOutdated' | 'runnerMissing' | 'cliMissing'
  | 'machineFailed' | 'unsynced' | 'unreadable' | 'projectNotFound' | 'projectName' | 'projectFolder'
  | 'missing' | 'notAFolder' | 'ignorePattern' | 'projectExists' | 'projectOverlaps' | 'projectHome'
  | 'projectOwnData' | 'projectKeys' | 'chooseFolderAgain' | 'notInProject' | 'finderFailed' | 'blockedHost' | 'blockedWildcard'
  | 'tooBroad' | 'envVariable' | 'byPreset' | 'notBlocked' | 'proxyAddress' | 'proxyHost' | 'proxyPort'
  | 'proxyLogin' | 'proxyPassword' | 'proxyLine' | 'proxyNotFound' | 'proxyDuplicate' | 'proxyInUse' | 'proxyName' | 'passwordTwice' | 'secretMissing' | 'wireGuard' | 'torBridge' | 'sshExit' | 'screen'
  | 'browserValue' | 'browserCores' | 'browserOpen' | 'browserData' | 'browserFailed' | 'browserLate' | 'machineLate'
  | 'cookieFile' | 'browserAddon' | 'browserUpdate' | 'appUpdate' | 'transfer' | 'nativeHostValue'
  | 'pageAddress' | 'viewClosed' | 'apiKey' | 'endpointValue' | 'endpointInUse' | 'variableValue' | 'onlySignIn'
  | 'notInstalled' | 'noExit' | 'exitDown' | 'exitPin' | 'entryIncompatible' | 'hostBuildTrustDigest' | 'hostBuildTool' | 'hostBuildScan'
  | 'terminalEnded' | 'terminalAppFailed' | 'clipboard' | 'logDays'
  | 'machineSetup' | 'networkStopped' | 'machineCrashed' | 'agentSilent' | 'agentFailed' | 'bootStopped'
  | 'statusUnreadable' | 'projectTooLarge' | 'diskNearlyFull' | 'bothChanged' | 'syncUnreachable' | 'syncBroke'
  | 'syncFailed' | 'noAccount' | 'file' | 'fileName' | 'chooseFilesAgain'
  | 'onServer' | 'serverCpuSpoofUnsupported' | 'serverNotFound' | 'serverUnusable' | 'serverInUse'
  | 'serverDirectHostLimit' | 'directHostUnsupported' | 'serverValue' | 'encryption'
  | 'noServerPart' | 'serverPartFailed'
  | 'storeLocked' | 'storePassword' | 'storeSignedOut' | 'storeMissing' | 'storeLate' | 'storeFailed' | 'storePlace' | 'storeSame' | 'recoveryKey'
  | 'folderNotFound' | 'folderExists' | 'folderValue'
  | 'templateNotFound' | 'templateExists' | 'templateValue'
  | 'bundle'
  | 'vaultNotFound' | 'vaultValue'
  | 'snapshotNotFound' | 'snapshot' | 'externalApp'

/** The field a refused value was typed into. */
export type CoreErrorField = 'name' | 'hostname' | 'user' | 'midr'

/** A failed command as the core sends it. */
export type CoreErrorData = {
  kind: CoreErrorKind
  code: CoreErrorCode
  params?: Record<string, string>
  field?: CoreErrorField
}

/** A start or stop that failed, as the core reports it after the fact. */
export type MachineError = CoreErrorData & { id: string }
