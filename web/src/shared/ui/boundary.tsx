/* Protection against one bad screen (carried over from veil's `Boundary`).

   Without an error boundary React tears down the whole tree: a blank window
   with nothing to press. The boundary shows what broke and a way out — a
   reload — on the page's own background, full screen (a block with padding
   gave a grey stripe across in veil). */
import { Component } from 'react'
import type { ErrorInfo, ReactNode } from 'react'

import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'

type Props = { children: ReactNode }
type State = { error: Error | null }

export class Boundary extends Component<Props, State> {
  state: State = { error: null }

  static getDerivedStateFromError(error: Error): State {
    return { error }
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    // To the console — so the reason is not lost: it is the only trace.
    console.error(t('anclav: the screen crashed'), error, info.componentStack)
  }

  render() {
    if (!this.state.error) return this.props.children
    return (
      <div className="flex min-h-dvh w-full bg-background px-4 py-12">
        <div data-tauri-drag-region aria-hidden className="fixed inset-x-0 top-0 h-(--workspace-topbar-height)" />
        <div className="mx-auto flex w-full max-w-xl flex-col gap-3" role="alert">
          <h2 className="text-base font-medium text-foreground">{t('The screen crashed')}</h2>
          <p className="text-sm text-muted-foreground">
            {t('The screen got data in an unexpected shape. Reloading the window usually helps; your profiles are not affected.')}
          </p>
          <pre className="m-0 max-h-40 overflow-auto rounded-md border border-error/32 bg-error-surface p-3 font-mono text-xs whitespace-pre-wrap text-error-foreground [overflow-wrap:anywhere]">
            {String(this.state.error?.message || this.state.error)}
          </pre>
          <div className="flex flex-wrap gap-2">
            <Button onClick={() => window.location.reload()}>{t('Reload')}</Button>
          </div>
        </div>
      </div>
    )
  }
}
