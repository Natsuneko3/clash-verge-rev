import { ChevronRightRounded, SettingsOutlined } from '@mui/icons-material'
import { useTranslation } from 'react-i18next'
import { NavLink } from 'react-router'

import { useTsubasa } from '@/hooks/use-tsubasa'
import { navigationItems as items } from '@/pages/_navigation-meta'

export function Capsule() {
  const { t } = useTranslation()
  const { data } = useTsubasa()
  return (
    <header
      data-tauri-drag-region="true"
      className="focus-header"
      data-opaque={data?.reducedTransparency}
    >
      <span className="focus-brand" data-tauri-drag-region="true">
        <svg
          aria-hidden="true"
          width="24"
          height="24"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M3 14 4.6 4.5 10 8h4l5.4-3.5L21 14c0 4-4 6-9 6s-9-2-9-6Z" />
          <path d="M8.5 13v1m7-1v1" />
        </svg>
        <span>NatsuClash</span>
      </span>
      <nav className="focus-nav">
        {[items.home, items.proxies, items.profiles].map((item) => (
          <NavLink key={item.path} end to={item.path}>
            {t(item.label)}
          </NavLink>
        ))}
      </nav>
      <NavLink
        className="focus-options"
        to={items.settings.path}
        aria-label={t(items.settings.label)}
        title={t(items.settings.label)}
      >
        <SettingsOutlined fontSize="small" />
      </NavLink>
    </header>
  )
}

export function Tools() {
  const { t } = useTranslation()
  return (
    <section className="focus-tools">
      <h2>{t('layout.focus.tools')}</h2>
      <div>
        {[
          items.connections,
          items.rules,
          items.logs,
          items.unlock,
          { path: '/details', label: 'layout.focus.details' as const },
        ].map((item) => (
          <NavLink to={item.path} key={item.path}>
            {t(item.label)}
            <ChevronRightRounded fontSize="small" />
          </NavLink>
        ))}
      </div>
      <small>NatsuClash · Clash Verge Rev · GPL-3.0</small>
    </section>
  )
}
