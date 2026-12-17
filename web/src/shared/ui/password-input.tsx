/* A password field with an eye for typed text and a secure copy action for a
   password already stored in Secret Store:
   - While empty with `onCopySaved`: hides the eye and shows a direct Copy
     button that copies the secret straight from Rust to the OS clipboard
     without ever returning the password to the web view.
   - While typing a new value: shows the eye to reveal/mask what is typed.
   - Re-masks automatically when emptied or when the window is hidden. */
import { CopyIcon, EyeIcon, EyeOffIcon } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'

import { t } from '~/shared/i18n'
import { IconButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { InputGroup, InputGroupAddon, InputGroupInput } from '~/shared/ui/input-group'
import type { InputProps } from '~/shared/ui/input'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

export function PasswordInput({
  value, showLabel, hideLabel, onCopySaved, className, ...props
}: Omit<InputProps, 'type' | 'value' | 'className'> & {
  value: string
  className?: string
  /** The eye's name while typed text is masked («Show the password»). */
  showLabel: string
  /** … and while it is shown. */
  hideLabel: string
  /** Copies a saved password directly via Rust clipboard without exposing it to the UI. */
  onCopySaved?: () => Promise<void>
}) {
  const [shown, setShown] = useState(false)
  const [copying, setCopying] = useState(false)
  const mountedRef = useRef(true)

  if (shown && value === '') setShown(false)

  useEffect(() => {
    mountedRef.current = true
    const hide = () => { if (document.hidden) setShown(false) }
    document.addEventListener('visibilitychange', hide)
    return () => {
      mountedRef.current = false
      document.removeEventListener('visibilitychange', hide)
    }
  }, [])

  const showCopySaved = value === '' && Boolean(onCopySaved)
  const btnSize = props.size === 'sm' ? 'icon-micro' : 'icon-xs'

  const copySaved = () => {
    if (!onCopySaved || copying) return
    setCopying(true)
    onCopySaved()
      .then(() => {
        showToast(t('Copied password · clears in 30s'), 'success')
      }, showError)
      .finally(() => {
        if (mountedRef.current) setCopying(false)
      })
  }

  return (
    <InputGroup className={className}>
      <InputGroupInput {...props} type={shown ? 'text' : 'password'} value={value} />
      <InputGroupAddon align="inline-end">
        {showCopySaved ? (
          <IconButton size={btnSize} label={t('Copy password')} hint={t('Copy the saved password; the clipboard clears itself in 30 seconds')}
            disabled={copying} onClick={copySaved}>
            {copying ? <Spinner /> : <CopyIcon aria-hidden />}
          </IconButton>
        ) : (
          <IconButton
            size={btnSize}
            label={shown ? hideLabel : showLabel}
            disabled={value === ''}
            onClick={() => setShown(s => !s)}
          >
            {shown ? <EyeOffIcon aria-hidden /> : <EyeIcon aria-hidden />}
          </IconButton>
        )}
      </InputGroupAddon>
    </InputGroup>
  )
}
