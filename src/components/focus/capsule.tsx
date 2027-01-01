import { ChevronRightRounded, SettingsOutlined } from '@mui/icons-material'
import { useTranslation } from 'react-i18next'
import { NavLink } from 'react-router'

import BrandIcon from '@/assets/image/logo.svg?react'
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
        <BrandIcon aria-hidden="true" width="24" height="24" />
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
          { path: '/sites', label: 'layout.sites.title' as const },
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
