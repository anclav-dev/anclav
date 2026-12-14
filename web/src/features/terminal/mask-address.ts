/* An address as the greeting shows it: its first two parts and dots for the
   rest, since a terminal ends up in screenshots and screen shares («203.0.•.•»,
   «2001:db8:•:•»). Anything that is not an address is shown as it is. */
const IPV4 = /^(\d{1,3})\.(\d{1,3})\.\d{1,3}\.\d{1,3}$/
const DOT = '•'

export function maskedAddress(address: string): string {
  const v4 = IPV4.exec(address)
  if (v4) return `${v4[1]}.${v4[2]}.${DOT}.${DOT}`
  if (address.includes(':')) {
    const groups = address.split(':').filter(Boolean)
    if (groups.length >= 2) return `${groups[0]}:${groups[1]}:${DOT}:${DOT}`
  }
  return address
}
