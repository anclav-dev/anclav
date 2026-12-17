/* Web addresses as the browser's own `URL` reads them, never by pattern: a
   user part (`user@host`), a port, an IPv6 address in brackets or a dot at the
   end of the name are all read the way the browser in the machine reads them. */

/** The address when it is a web page's (http or https); null otherwise. */
function webUrl(text: string): URL | null {
  try {
    const url = new URL(text.trim())
    return url.protocol === 'http:' || url.protocol === 'https:' ? url : null
  } catch {
    return null
  }
}

/** Whether the address is a web page's (http or https). */
export function isWebPage(text: string): boolean {
  return webUrl(text) !== null
}

/** The name of a web page's host, lowercase, without the dot that may end it
 *  (`[::1]` for an IPv6 address); null when the address is not a web page's. */
export function webHost(text: string): string | null {
  const host = webUrl(text)?.hostname.replace(/\.$/, '')
  return host || null
}
