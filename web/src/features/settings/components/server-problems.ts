/* What keeps machines from running on a server, each with its fix and
   copyable command using the server's real SSH username. */
import type { ServerProblem } from '~/shared/api'
import { t } from '~/shared/i18n'

export type ServerProblemInfo = {
  title: string
  fix: string
  command?: string
}

const SERVER_USER_RE = /^[a-z_][a-z0-9_-]{0,31}$/

export function serverProblemInfo(problem: ServerProblem, user: string): ServerProblemInfo {
  const trimmed = user.trim()
  const safeUser = SERVER_USER_RE.test(trimmed) ? trimmed : 'anclav'
  switch (problem) {
    case 'notLinux':
      return { title: t('Not Linux'), fix: t('Machines run on Linux servers only.') }
    case 'arch':
      return { title: t('Another processor'), fix: t('Machines run on x86_64 and arm64 servers.') }
    case 'noKvm':
      return {
        title: t('No KVM'),
        fix: t('The server has no /dev/kvm: a VPS without nested virtualization cannot run machines. Choose a dedicated server or a plan with KVM.'),
      }
    case 'kvmDenied':
      return {
        title: t('KVM not allowed'),
        fix: t('Add {user} to the kvm group, then log in again:', { user: safeUser }),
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
        title: t('Machines would stop at logout'),
        fix: t('«Install» turns lingering on; if the server refuses, run for {user}:', { user: safeUser }),
        command: `sudo loginctl enable-linger ${safeUser}`,
      }
  }
}
