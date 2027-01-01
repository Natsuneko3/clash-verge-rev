import { expect, it } from 'vitest'

import {
  visibleProxyView,
  visibleChains,
  hiddenGroupNames,
  type ProxyGroupView,
  type ProxyViewV1,
} from './proxy-view'

const group = (name: string, type: string): ProxyGroupView => ({
  name,
  type,
  udp: false,
  xudp: false,
  tfo: false,
  mptcp: false,
  smux: false,
  history: [],
  members: [],
})
const secret = { ...group('private', 'URLTest'), hidden: true }
const route: ProxyGroupView = {
  ...group('route', 'Selector'),
  now: 'private',
  fixed: 'private',
  members: [
    { kind: 'group', name: 'private' },
    { kind: 'group', name: 'auto' },
    { kind: 'group', name: 'backup' },
  ],
}
const view: ProxyViewV1 = {
  schemaVersion: 1,
  orderSource: 'runtime',
  providerState: 'ready',
  direct: null,
  records: {},
  standalone: [],
  providers: [],
  global: { ...route, name: 'GLOBAL' },
  groups: [
    route,
    secret,
    group('auto', 'URLTest'),
    group('backup', 'Fallback'),
  ],
}

it('hides nested and global references without changing the routing snapshot', () => {
  const result = visibleProxyView(view)
  expect(JSON.stringify(result)).not.toContain('private')
  expect(result.groups.map((item) => item.type)).toEqual([
    'Selector',
    'URLTest',
    'Fallback',
  ])
  expect(result.global?.members.map((member) => member.name)).toEqual([
    'auto',
    'backup',
  ])
  expect(view.global?.now).toBe('private')
  expect(view.groups[0].members).toHaveLength(3)
})
it('removes hidden global groups and preserves visible snapshots', () => {
  const result = visibleProxyView({
    ...view,
    global: { ...secret, name: 'GLOBAL' },
  })
  expect(result.global).toBeNull()
  expect(visibleProxyView(result)).toBe(result)
})

it('keeps private groups out of saved chains and unresolved members', () => {
  const chain = { name: 'saved', nodes: ['a', 'b'], previous: null }
  expect(
    visibleChains(
      {
        route: chain,
        private: chain,
        auto: { ...chain, nodes: ['private', 'a'] },
      },
      hiddenGroupNames(view),
    ),
  ).toEqual({ route: chain })
  const nested = {
    ...route,
    members: [
      {
        kind: 'unresolved' as const,
        name: 'private',
        reason: 'missing' as const,
      },
    ],
  }
  expect(
    visibleProxyView({ ...view, groups: [secret, nested] }).groups[0].members,
  ).toEqual([])
})

it('keeps the main route list private after a separate route inspection', () => {
  const inspected = view.groups.find((item) => item.name === route.now)
  expect(inspected?.hidden).toBe(true)
  const main = visibleProxyView(view)
  expect(main.groups.some((item) => item.name === inspected?.name)).toBe(false)
  expect(main.groups[0].now).toBeUndefined()
  expect(main.groups[0].fixed).toBeUndefined()
  expect(main.global?.now).toBeUndefined()
  expect(main.global?.fixed).toBeUndefined()
  expect(route.now).toBe(inspected?.name)
})
