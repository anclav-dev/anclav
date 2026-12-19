/* The computer's tools a profile's machine may use (ADR 0038) for `coreApi`
   (`api.ts`), taking `call` and `subscribe` so Tauri's `invoke` stays strictly
   confined to `api.ts`. Commands in `apps/desktop/src/computer_tools.rs`. */
import type { ComputerToolsApi } from './api-types-computer-tools'

type CallFn = <T>(command: string, args?: Record<string, unknown>) => Promise<T>
type SubscribeFn = <T>(event: string, listener: (payload: T) => void) => () => void

export function coreToolsApi(call: CallFn, subscribe: SubscribeFn): ComputerToolsApi {
  return {
    computerTools: profileId => call('computer_tools', { profileId }),
    rescanComputerTools: profileId => call('rescan_computer_tools', { profileId }),
    setToolEnabled: (profileId, toolId, enabled) => call('set_tool_enabled', { profileId, toolId, enabled }),
    setToolSetEnabled: (profileId, setId, enabled) => call('set_tool_set_enabled', { profileId, setId, enabled }),
    setToolGrant: (profileId, toolId, grant) => call('set_tool_grant', { profileId, toolId, grant }),
    chooseCustomToolPath: kind => call('choose_custom_tool_path', { kind }),
    addCustomTool: (profileId, kind, path, name) => call('add_custom_tool', { profileId, kind, path, name }),
    removeCustomTool: (profileId, toolId) => call('remove_custom_tool', { profileId, toolId }),
    toolRuns: profileId => call('tool_runs', { profileId }),
    toolAsks: () => call('tool_asks'),
    answerToolAsk: (askId, answer) => call('answer_tool_ask', { askId, answer }),
    onToolAsks: listener => subscribe('tool-asks', listener),
  }
}
