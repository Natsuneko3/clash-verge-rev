import { expect, it } from 'vitest'

import { appendClosed } from '@/hooks/connection-history'

import { groupSites, matchesFilter, siteHost } from './sites'

it.each([
  [' https://API.Example:443/a?q=1#tag ', 'api.example'],
  ['portal.web.test.', 'portal.web.test'],
  ['api.example:443', 'api.example'],
  ['//example.test/a', 'example.test'],
  ['192.0.2.1:8080', '192.0.2.1'],
  ['[2001:db8::1]:443', '2001:db8::1'],
  ['2001:0db8::1', '2001:db8::1'],
  ['例子.test', 'xn--fsqu00a.test'],
  ['bad host', ''],
  ['https://', ''],
  ['bad..test', ''],
])('normalizes %s', (input, host) => expect(siteHost(input)).toBe(host))

const connection = (id: number, exit = 'node') => ({
  id: String(id),
  metadata: {
    host: 'API.Example',
    destinationIP: '192.0.2.1',
    network: 'tcp',
    sourceIP: '',
    sourcePort: '',
    destinationPort: '443',
    type: 'HTTP',
  },
  start: new Date(id * 1000).toISOString(),
  rule: 'RuleSet',
  rulePayload: 'test',
  chains: [exit, 'private', 'group'],
  download: 2,
  upload: 1,
})

it('groups distinct IDs, preserves hidden hops and uses the most recent route', () => {
  const latest = connection(3)
  const [site] = groupSites(
    [connection(1, 'DIRECT'), latest],
    [latest, connection(2)],
  )
  expect(site).toMatchObject({
    host: 'api.example',
    active: 2,
    count: 3,
    bytes: 9,
    latest: { chain: 'group → private → node', count: 2, time: 3000 },
  })
  expect(site.traces.size).toBe(2)
  expect(latest.chains[0]).toBe('node')
  expect(matchesFilter(site, 'proxy')).toBe(true)
  expect(matchesFilter(site, 'direct')).toBe(false)
  expect(matchesFilter(site, 'active')).toBe(true)
})

it('falls back to the destination IP and distinguishes direct from rejected', () => {
  const item = connection(1, 'DIRECT')
  item.metadata.host = ''
  const [site] = groupSites([], [item])
  expect(site.host).toBe('192.0.2.1')
  expect(matchesFilter(site, 'direct')).toBe(true)
  expect(matchesFilter(site, 'active')).toBe(false)
  expect(
    matchesFilter(groupSites([connection(2, 'REJECT')], [])[0], 'proxy'),
  ).toBe(false)
})

it('shares the bounded connection history across multiple snapshots', () => {
  const batch = Array.from({ length: 520 }, (_, i) => connection(i))
  const first = appendClosed([], new Map(batch.map((item) => [item.id, item])))
  const end = appendClosed(first, new Map([['521', connection(521)]]))
  expect(first).toHaveLength(500)
  expect(first[0].id).toBe('20')
  expect(end).toHaveLength(500)
  expect(end[0].id).toBe('21')
  expect(groupSites([], end)[0].count).toBe(500)
})
