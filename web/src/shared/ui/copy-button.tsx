/* «Copy» beside a value that is not secret (a public key, a fingerprint, a
   command): an icon button that shows a check for a moment after it copied. */
import { useEffect, useState } from 'react'
import { CheckIcon, CopyIcon } from 'lucide-react'

import { api } from '~/shared/api'
import { IconButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'

const SHOWN_MS = 1500

export function CopyButton({ text, label }: { text: string; label: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), SHOWN_MS)
    return () => window.clearTimeout(timer)
  }, [copied])
  return (
    <IconButton label={label} onClick={() => { api.clipboardWrite(text).then(() => setCopied(true), showError) }}>
      {copied ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
    </IconButton>
  )
}
