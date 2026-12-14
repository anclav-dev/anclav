/* A password field with an eye: it shows or masks the text that is IN the field
   (typed, or filled from a pasted line). Nothing is shown while the field is
   empty, so the eye waits; a password the app only keeps (never sent to the
   page) is not here to show. The field goes back to masked when it empties
   (a save clears it), when the window is hidden, and when the panel unmounts. */
import { EyeIcon, EyeOffIcon } from 'lucide-react'
import { useEffect, useState } from 'react'

import { IconButton } from '~/shared/ui/button'
import { InputGroup, InputGroupAddon, InputGroupInput } from '~/shared/ui/input-group'
import type { InputProps } from '~/shared/ui/input'

export function PasswordInput({ value, showLabel, hideLabel, className, ...props }: Omit<InputProps, 'type' | 'value' | 'className'> & {
  value: string
  className?: string
  /** The eye's name while the text is masked («Show the password»). */
  showLabel: string
  /** … and while it is shown. */
  hideLabel: string
}) {
  const [shown, setShown] = useState(false)
  if (shown && value === '') setShown(false)
  useEffect(() => {
    const hide = () => { if (document.hidden) setShown(false) }
    document.addEventListener('visibilitychange', hide)
    return () => document.removeEventListener('visibilitychange', hide)
  }, [])
  return (
    <InputGroup className={className}>
      <InputGroupInput {...props} type={shown ? 'text' : 'password'} value={value} />
      <InputGroupAddon align="inline-end">
        <IconButton size={props.size === 'sm' ? 'icon-micro' : 'icon-xs'} label={shown ? hideLabel : showLabel}
          disabled={value === ''} onClick={() => setShown(s => !s)}>
          {shown ? <EyeOffIcon aria-hidden /> : <EyeIcon aria-hidden />}
        </IconButton>
      </InputGroupAddon>
    </InputGroup>
  )
}
