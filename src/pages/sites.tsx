import { useDeferredValue, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'

import { groupSites, matchesFilter, siteHost } from '@/components/focus/sites'
import { useConnectionData } from '@/hooks/use-connection-data'
import { useVisibility } from '@/hooks/use-visibility'
import { lookupSiteRoute } from '@/services/cmds'
import parseTraffic from '@/utils/parse-traffic'

const filters = ['all', 'proxy', 'direct', 'active'] as const
const time = new Intl.DateTimeFormat(undefined, {
  month: 'numeric',
  day: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
})
type Site = ReturnType<typeof groupSites>[number]

function Trace({ trace }: { trace: Site['latest'] }) {
  return (
    <div className="site-trace">
      <strong>{trace.chain || '—'}</strong>
      <small>
        {trace.rule || '—'} · {trace.time ? time.format(trace.time) : '—'} · ×
        {trace.count}
      </small>
    </div>
  )
}

function Lookup({ host, refresh }: { host: string; refresh: boolean }) {
  const { t } = useTranslation()
  const [result, setResult] = useState<Awaited<
    ReturnType<typeof lookupSiteRoute>
  > | null>()
  useEffect(() => {
    let cancelled = false
    let timer: number
    const run = async () => {
      try {
        const answer = await lookupSiteRoute(host)
        if (!cancelled) setResult(answer)
      } catch {
        if (!cancelled) setResult(null)
      }
      if (refresh && !cancelled) timer = window.setTimeout(run, 10000)
    }
    timer = window.setTimeout(run, 220)
    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [host, refresh])
  return (
    <section aria-live="polite" className="site-lookup">
      <small>
        {t('layout.sites.estimate')} · {host}
      </small>
      {!result ? (
        <strong>{result === null ? t('layout.focus.unavailable') : '…'}</strong>
      ) : (
        <>
          <strong>
            {result.chain.join(' → ') || '—'}{' '}
            {result.delay ? ' · ' + result.delay + ' ms' : ''}
          </strong>
          <span>
            {[
              result.mode.toUpperCase(),
              result.rule,
              result.payload,
              result.hidden ? t('layout.sites.hidden') : '',
            ]
              .filter(Boolean)
              .join(' · ')}
          </span>
          {!result.resolved && <small>{t('layout.sites.unresolved')}</small>}
          {result.uncertain.length > 0 && (
            <small>
              {t('layout.sites.unknown')} · {result.uncertain.join(', ')}
            </small>
          )}
        </>
      )}
    </section>
  )
}

export default function SitesPage() {
  const { t } = useTranslation()
  const [query, setQuery] = useState('')
  const [filter, setFilter] = useState<(typeof filters)[number]>('all')
  const [paused, setPaused] =
    useState<ReturnType<typeof useConnectionData>['response']['data']>()
  const visible = useVisibility()
  const enabled = visible && !paused
  const {
    response: { data: live },
    clearClosedConnections,
  } = useConnectionData({ enabled })
  const data = paused ?? live
  const inputRef = useRef<HTMLInputElement>(null)
  const deferred = useDeferredValue(query.trim())
  const host = siteHost(deferred)
  const sites = useMemo(
    () => groupSites(data.activeConnections, data.closedConnections),
    [data.activeConnections, data.closedConnections],
  )
  const recent = host && sites.find((site) => site.host === host)
  const shown = sites.filter(
    (site) =>
      site.host.includes(host || deferred.toLowerCase()) &&
      matchesFilter(site, filter),
  )
  return (
    <div className="focus-scroll">
      <div className="site-page">
        <h1>{t('layout.sites.title')}</h1>
        <div className="site-panel">
          <input
            ref={inputRef}
            type="search"
            value={query}
            autoComplete="off"
            spellCheck={false}
            aria-label={t('layout.sites.search')}
            placeholder={t('layout.sites.search')}
            onChange={(event) => setQuery(event.target.value)}
            onPaste={(event) => {
              const value = event.clipboardData.getData('text')
              const normalized = siteHost(value)
              if (normalized) {
                event.preventDefault()
                setQuery(normalized)
              }
            }}
          />
          {host ? (
            <Lookup key={host} host={host} refresh={enabled} />
          ) : (
            deferred && <small>{t('layout.sites.invalid')}</small>
          )}
          {recent && (
            <section>
              <small>{t('layout.sites.actual')}</small>
              <Trace trace={recent.latest} />
            </section>
          )}
        </div>
        <div className="site-actions">
          <div>
            {filters.map((key) => (
              <button
                type="button"
                key={key}
                aria-pressed={filter === key}
                onClick={() => setFilter(key)}
              >
                {t(`layout.sites.${key}`)}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={() => setPaused(paused ? undefined : live)}
          >
            {t(paused ? 'layout.sites.resume' : 'layout.sites.pause')}
          </button>
          <button
            type="button"
            disabled={!data.closedConnections.length}
            onClick={() => {
              clearClosedConnections()
              if (paused) setPaused({ ...paused, closedConnections: [] })
            }}
          >
            {t('layout.sites.clear')}
          </button>
        </div>
        <small>
          {t('layout.sites.history')} · {shown.length}
        </small>
        <div className="site-panel">
          {!shown.length && <small>{t('layout.sites.empty')}</small>}
          {shown.map((site) => (
            <article key={site.host}>
              <button
                type="button"
                className="site-host"
                onClick={() => {
                  setQuery(site.host)
                  inputRef.current?.scrollIntoView({ block: 'start' })
                  inputRef.current?.focus()
                }}
              >
                <span>{site.host}</span>
                <small>
                  {site.active
                    ? t('layout.sites.active')
                    : t('layout.sites.recent')}{' '}
                  · {site.active}/{site.count} ·{' '}
                  {parseTraffic(site.bytes).join(' ')}
                </small>
              </button>
              <Trace trace={site.latest} />
              {site.traces.size > 1 && (
                <details>
                  <summary>
                    {t('layout.sites.traces')} · {site.traces.size}
                  </summary>
                  {[...site.traces]
                    .sort(([, a], [, b]) => b.time - a.time)
                    .map(([key, trace]) => (
                      <Trace key={key} trace={trace} />
                    ))}
                </details>
              )}
            </article>
          ))}
        </div>
      </div>
    </div>
  )
}
