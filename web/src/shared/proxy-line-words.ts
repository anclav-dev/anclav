/* Why a pasted proxy line cannot be read, in the person's words. The core sends a
   reason (`apps/desktop/src/error_codes.rs`, `ProxyLine`), never the line. */
import { t } from './i18n'

export function proxyLineWords(why: string): string {
  switch (why) {
    case 'empty': return t('Paste a proxy line: there is nothing to read.')
    case 'lines': return t('Paste one line: the text has several.')
    case 'scheme': return t('The proxy type must be http://, socks5://, socks5h:// or socks://.')
    case 'https': return t('https:// proxies are not supported: use http:// or socks5://.')
    case 'portMissing': return t('The line has no port: add it as host:port.')
    case 'escape': return t('A % in the user or password needs two hex digits after it; a % itself is %25.')
    default: return t('The line is not like host:port, user:pass@host:port or host:port:user:pass.')
  }
}
