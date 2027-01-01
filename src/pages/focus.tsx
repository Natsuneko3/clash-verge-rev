import { useLockFn } from 'ahooks'
import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'

import { Switch } from '@/components/base'
import { TsubasaCard } from '@/components/focus/tsubasa'
import { groupStrategy } from '@/components/proxy/group-strategy'
import { useClashModeController } from '@/hooks/use-clash-mode-controller'
import { useGroupDelays } from '@/hooks/use-group-delays'
import { useProfiles } from '@/hooks/use-profiles'
import { useSystemProxyState } from '@/hooks/use-system-proxy-state'
import { useSystemState } from '@/hooks/use-system-state'
import { useTrafficData } from '@/hooks/use-traffic-data'
import { useVerge } from '@/hooks/use-verge'
import { useVisibility } from '@/hooks/use-visibility'
import { useProxiesData, useRulesData } from '@/providers/app-data-context'
import { showNotice } from '@/services/notice-service'
import { requestService } from '@/services/service-request'
import {
  findCurrentGroupMember,
  type ProxyGroupView,
  type ProxyViewV1,
} from '@/types/proxy-view'
import parseTraffic from '@/utils/parse-traffic'

function Speed() {
  const { t } = useTranslation()
  const visible = useVisibility()
  const {
    response: { data },
  } = useTrafficData({ enabled: visible })
  return (
    <span className="focus-speed" aria-label={t('layout.focus.speed')}>
      ↓ {parseTraffic(data?.down ?? 0).join(' ')}/s&emsp;↑{' '}
      {parseTraffic(data?.up ?? 0).join(' ')}/s
    </span>
  )
}

function resolveRoute(view: ProxyViewV1, group: ProxyGroupView) {
  const seen = new Set<string>()
  let route = group
  while (!seen.has(route.name)) {
    seen.add(route.name)
    const member = findCurrentGroupMember(view, route)?.member
    if (member?.kind !== 'group') return { route, member }
    route = member.group
  }
  return { route, member: undefined }
}

function RouteName({
  view,
  group,
  compact = false,
}: {
  view: ProxyViewV1
  group: ProxyGroupView
  compact?: boolean
}) {
  const { t } = useTranslation()
  const { route, member } = resolveRoute(view, group)
  const delay = useGroupDelays(route.name, member, false)
  const label = member?.ref.name ?? route.now ?? t('layout.focus.noRoute')
  const strategy = groupStrategy(group)
  const node = <span className="focus-node">{label}</span>
  const latency = (
    <span className="focus-ms">
      {typeof delay === 'number' && delay > 0 && delay < 1e6
        ? `${delay} ms`
        : '—'}
    </span>
  )
  if (compact)
    return (
      <>
        {node}
        {latency}
      </>
    )
  return (
    <Link className="focus-row" to="/proxies">
      <span className="focus-copy">
        <strong>
          {group.name}
          {strategy && <em>{t(strategy)}</em>}
        </strong>
        <small>{node}</small>
      </span>
      {latency}
    </Link>
  )
}

export default function Focus() {
  const { t } = useTranslation()
  const { indicator, toggleSystemProxy } = useSystemProxyState()
  const { verge, patchVerge } = useVerge()
  const { current } = useProfiles()
  const { currentMode } = useClashModeController()
  const { runState, isTunModeAvailable, isLoading } = useSystemState()
  const { proxyView: view } = useProxiesData()
  const { rules } = useRulesData()
  const [busy, setBusy] = useState(false)
  const automatic =
    view?.groups.filter(
      (group) => group.type === 'URLTest' || group.type === 'Fallback',
    ) ?? []
  const match = rules.find((rule) => rule.type === 'Match')?.proxy
  const group =
    currentMode === 'global'
      ? view?.global
      : currentMode === 'direct'
        ? null
        : (view?.groups.find((g) => g.name === match) ??
          automatic[0] ??
          view?.groups[0])
  const tun = Boolean(verge?.enable_tun_mode && isTunModeAvailable)
  const onPower = useLockFn(async () => {
    if (!indicator && !isLoading && runState.mode === 'NotRunning') {
      showNotice.error('settings.feedback.errors.sysproxy.coreNotReady')
      return
    }
    setBusy(true)
    try {
      await toggleSystemProxy(!indicator)
    } catch (error) {
      showNotice.error(error)
    } finally {
      setBusy(false)
    }
  })
  const onTun = useLockFn(async () => {
    if (!tun && !isTunModeAvailable) {
      requestService({
        reason: 'tunNeedsService',
        restore: { enable_tun_mode: true },
      })
      return
    }
    try {
      await patchVerge({ enable_tun_mode: !tun })
    } catch (error) {
      showNotice.error(error)
    }
  })
  const active = indicator || tun
  const strategy =
    group && view ? groupStrategy(resolveRoute(view, group).route) : undefined
  return (
    <div className="focus-scroll">
      <div className="focus-home">
        <section className="focus-hero">
          <button
            type="button"
            className="focus-power"
            aria-label={t('layout.focus.proxy')}
            title={t('layout.focus.proxy')}
            aria-pressed={indicator}
            disabled={busy || isLoading}
            onClick={onPower}
          >
            <svg
              aria-hidden="true"
              viewBox="0 0 48 48"
              fill="none"
              stroke="currentColor"
              strokeWidth="4.2"
              strokeLinecap="round"
            >
              <path d="M24 5v19M13 11a17 17 0 1 0 22 0" />
            </svg>
          </button>
          <h1 aria-live="polite">
            {active ? t('layout.focus.on') : t('layout.focus.off')}
            {active && strategy && <> · {t(strategy)}</>}
          </h1>
          <div className="focus-route">
            {view && group ? (
              <RouteName view={view} group={group} compact />
            ) : (
              currentMode !== 'direct' && (
                <Link to="/profile">
                  {current ? t('layout.focus.noRoute') : t('layout.focus.add')}
                </Link>
              )
            )}
            {currentMode && (
              <Link to="/proxies">
                {t(`proxies.page.modes.${currentMode}`)}
              </Link>
            )}
            {active && (
              <span>
                {[tun ? 'TUN' : '', indicator ? t('layout.focus.proxy') : '']
                  .filter(Boolean)
                  .join(' + ')}
              </span>
            )}
          </div>
        </section>
        <div className="focus-pair">
          <TsubasaCard />
          <div className="focus-row">
            <span className="focus-copy">
              <strong>{t('layout.focus.tun')}</strong>
              <small>
                {!isTunModeAvailable
                  ? t('layout.focus.noService')
                  : tun
                    ? t('layout.focus.tunOn')
                    : t('layout.focus.tunOff')}
              </small>
            </span>
            <Switch
              checked={tun}
              disabled={isLoading}
              onChange={onTun}
              slotProps={{ input: { 'aria-label': t('layout.focus.tun') } }}
            />
          </div>
        </div>
        {view && automatic.length > 0 && (
          <div className="focus-pair focus-groups">
            {automatic.map((g) => (
              <RouteName key={g.name} group={g} view={view} />
            ))}
          </div>
        )}
        <footer>
          <Link to="/profile">{current?.name || t('layout.focus.add')}</Link>
          <Link to="/sites">{t('layout.sites.title')} ↗</Link>
          <Speed />
        </footer>
      </div>
    </div>
  )
}
