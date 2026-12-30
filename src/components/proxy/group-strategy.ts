import type { ProxyGroupView } from '@/types/proxy-view'

export function groupStrategy(
  group: Pick<ProxyGroupView, 'type' | 'fixed' | 'now'>,
) {
  if (group.fixed && group.fixed === group.now)
    return 'proxies.page.labels.fixed'
  if (group.type === 'URLTest') return 'proxies.page.labels.urlTest'
  if (group.type === 'Fallback') return 'proxies.page.labels.fallback'
  return undefined
}
