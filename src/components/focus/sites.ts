export function siteHost(input: string) {
  const value = input.trim()
  if (!value) return ''
  const source = /^[a-z][a-z0-9+.-]*:\/\//i.test(value)
    ? value
    : value.startsWith('//')
      ? 'http:' + value
      : 'http://' +
        (/^[0-9a-f:.]+$/i.test(value) && value.split(':').length > 2
          ? '[' + value + ']'
          : value)
  try {
    const host = new URL(source).hostname
      .toLowerCase()
      .replace(/^\[|\]$|\.$/g, '')
    return host.length <= 253 && !host.includes('..') ? host : ''
  } catch {
    return ''
  }
}

type Trace = {
  chain: string
  rule: string
  time: number
  exit: string
  count: number
}
type Site = {
  host: string
  active: number
  count: number
  bytes: number
  latest: Trace
  traces: Map<string, Trace>
}
type RecordItem = Pick<
  IConnectionsItem,
  'start' | 'id' | 'chains' | 'rule' | 'rulePayload' | 'download' | 'upload'
> & { metadata: Pick<IConnectionsItem['metadata'], 'host' | 'destinationIP'> }

export function groupSites(active: RecordItem[], closed: RecordItem[]) {
  const sites = new Map<string, Site>()
  const seen = new Set<string>()
  function add(item: RecordItem, live: boolean) {
    if (seen.has(item.id)) return
    seen.add(item.id)
    const host =
      siteHost(item.metadata.host) ||
      siteHost(item.metadata.destinationIP ?? '')
    if (!host) return
    const chain = [...item.chains].reverse().join(' → ')
    const rule = [item.rule, item.rulePayload].filter(Boolean).join(' · ')
    const key = JSON.stringify([item.chains, rule])
    const trace = {
      chain,
      rule,
      exit: item.chains[0] ?? '',
      time: Date.parse(item.start) || 0,
      count: 1,
    }
    let site = sites.get(host)
    if (!site) {
      site = {
        host,
        active: 0,
        count: 0,
        bytes: 0,
        latest: trace,
        traces: new Map(),
      }
      sites.set(host, site)
    }
    site.active += Number(live)
    site.count++
    site.bytes += item.upload + item.download
    const previous = site.traces.get(key)
    if (previous) {
      previous.time = Math.max(previous.time, trace.time)
      previous.count++
    } else site.traces.set(key, trace)
    const current = previous ?? trace
    if (current.time > site.latest.time) site.latest = current
  }
  active.forEach((item) => add(item, true))
  closed.forEach((item) => add(item, false))
  return [...sites.values()].sort((a, b) => b.latest.time - a.latest.time)
}

export function matchesFilter(
  site: Site,
  filter: 'all' | 'proxy' | 'direct' | 'active',
) {
  if (filter === 'all') return true
  if (filter === 'active') return site.active > 0
  const exit = site.latest.exit
  return filter === 'direct'
    ? exit === 'DIRECT'
    : !!exit && !['DIRECT', 'REJECT', 'REJECT-DROP', 'PASS'].includes(exit)
}
