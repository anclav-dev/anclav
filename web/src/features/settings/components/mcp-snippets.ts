/* Client-specific host MCP setup snippets (`anclav mcp` over stdio). */

export type McpClient = 'claude-code' | 'opencode' | 'claude-desktop' | 'json'

export const MCP_CLIENTS: readonly { id: McpClient; label: string; isCommand: boolean }[] = [
  { id: 'claude-code', label: 'Claude Code', isCommand: true },
  { id: 'opencode', label: 'OpenCode', isCommand: false },
  { id: 'claude-desktop', label: 'Claude Desktop', isCommand: false },
  { id: 'json', label: 'JSON', isCommand: false },
]

const PLAIN_SHELL_WORD = /^[A-Za-z0-9_./=:@,+-]+$/

function shellQuote(value: string): string {
  if (PLAIN_SHELL_WORD.test(value)) return value
  return `'${value.replace(/'/g, "'\\''")}'`
}

function buildJsonSnippet(cliPath: string): string {
  return JSON.stringify(
    {
      mcpServers: {
        anclav: {
          command: cliPath,
          args: ['mcp'],
        },
      },
    },
    null,
    2,
  )
}

function buildOpenCodeSnippet(cliPath: string): string {
  return JSON.stringify(
    {
      mcp: {
        anclav: {
          type: 'local',
          command: [cliPath, 'mcp'],
        },
      },
    },
    null,
    2,
  )
}

export function buildMcpSnippet(client: McpClient, cliPath: string): string {
  const bin = cliPath || 'anclav'
  if (client === 'claude-code') return `claude mcp add -s user anclav -- ${shellQuote(bin)} mcp`
  if (client === 'opencode') return buildOpenCodeSnippet(bin)
  return buildJsonSnippet(bin)
}
