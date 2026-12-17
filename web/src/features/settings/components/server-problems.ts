/* What keeps machines from running on a server, under the server's «More»:
   each with a plain explanation, its fix and a copyable command using the
   server's real SSH username. A server without virtualization is not a dead
   end: profiles run there in Direct VPS mode (ADR 0032). */
import type { ServerProblem } from '~/shared/api'
import { t } from '~/shared/i18n'

import type { ServerMode } from './server-status'

export type ServerProblemInfo = {
  title: string
  fix: string
  command?: string
  /** Only a note: profiles still run there (another way). */
  note?: boolean
}

const SERVER_USER_RE = /^[a-z_][a-z0-9_-]{0,31}$/

export function serverProblemInfo(problem: ServerProblem, user: string, mode: ServerMode | null = null): ServerProblemInfo {
  const trimmed = user.trim()
  const safeUser = SERVER_USER_RE.test(trimmed) ? trimmed : 'anclav'
  switch (problem) {
    case 'notLinux':
      return { title: t('Not Linux'), fix: t('Machines run on Linux servers only.') }
    case 'arch':
      return { title: t('Another processor'), fix: t('Machines run on x86_64 and arm64 servers.') }
    case 'noKvm':
      return mode === 'direct'
        ? {
            title: t('No hardware virtualization (KVM)'),
            fix: t('The server has no /dev/kvm, so profiles cannot run as separate virtual machines here; they run in Direct VPS mode instead. For virtual machines, choose a plan with KVM.'),
            note: true,
          }
        : {
            title: t('No hardware virtualization (KVM)'),
            fix: t('The server has no /dev/kvm: profiles cannot run as separate virtual machines here. Choose a dedicated server or a plan with KVM.'),
          }
    case 'kvmDenied':
      return {
        title: t('Virtualization not allowed for {user}', { user: safeUser }),
        fix: t('The server has KVM, but {user} may not use it. Add {user} to the kvm group, then log in again:', { user: safeUser }),
        command: `sudo usermod -aG kvm ${safeUser}`,
      }
    case 'noSystemdUser':
      return {
        title: t('No systemd for the user'),
        fix: t('Machines run as the user’s services. Enable lingering for {user}:', { user: safeUser }),
        command: `sudo loginctl enable-linger ${safeUser}`,
      }
    case 'lowDisk':
      return { title: t('Little free space'), fix: t('Free at least 10 GB in the user’s home.') }
    case 'noLinger':
      return {
        title: t('Machines would stop when you log out'),
        fix: t('Installing the app’s part turns this off (Linux calls it «lingering»). If the server refuses, run for {user}:', { user: safeUser }),
        command: `sudo loginctl enable-linger ${safeUser}`,
      }
  }
}
