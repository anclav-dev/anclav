/* A server's check in one line, with a dot for the whole. */
import type { ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Dot, type DotTone } from '~/shared/ui/dot'
import { VisibleText } from '~/shared/ui/visible-text'

/** Whose part of the way failed, in words. */
function unreachable(server: ServerView): string {
  if (server.health.hop === 'route') {
    const fallback = server.route.kind === 'wireguard' ? t('the WireGuard tunnel') : t('the proxy')
    return t('No connection through {route}', { route: server.route.endpoint ?? fallback })
  }
  return t('The server does not let the app in')
}

export function HealthLine({ server }: { server: ServerView }) {
  const h = server.health
  let tone: DotTone = 'off'
  let text = t('Not checked yet')
  let cpuIdentityNote: string | null = null
  if (h.state === 'unreachable') {
    tone = 'broken'
    text = unreachable(server)
  } else if (h.state === 'checked' && h.facts) {
    tone = server.usable ? 'ok' : 'attention'
    const isDirectOnly = !server.supportsMicroVm && server.supportsDirectHost
    const free = h.facts.freeGib === null ? '' : ` · ${t('{n} GB free', { n: String(h.facts.freeGib) })}`
    const crypt = !isDirectOnly && h.facts.gocryptfs ? ' · gocryptfs' : ''
    const mode = isDirectOnly ? ` · ${t('Direct VPS · 1 profile')}` : ''
    text = `${server.usable ? t('Ready') : t('Machines cannot run here')}${mode} · ${h.facts.machine} · ${t('kernel {v}', { v: h.facts.kernel })}${free}${crypt}`
    if (server.usable && server.supportsMicroVm && !h.facts.supportsCpuSpoof) {
      cpuIdentityNote = t('Custom CPU identity unavailable (requires arm64 Linux 6.15+).')
    }
  }
  return (
    <span className="flex min-w-0 flex-col gap-0.5">
      <span className="flex items-center gap-1.5">
        <Dot tone={tone} />
        <span><VisibleText text={text} /></span>
      </span>
      {cpuIdentityNote ? <span className="text-xs text-muted-foreground">{cpuIdentityNote}</span> : null}
      {h.reason ? <span className="break-all font-mono text-xs text-muted-foreground"><VisibleText text={h.reason} /></span> : null}
    </span>
  )
}
