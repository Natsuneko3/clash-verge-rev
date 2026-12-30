import { ChevronRightRounded } from '@mui/icons-material'
import { useTranslation } from 'react-i18next'
import { Link } from 'react-router'

import { Switch } from '@/components/base'
import { useTsubasa } from '@/hooks/use-tsubasa'

export function TsubasaCard() {
  const { t } = useTranslation()
  const { enabled, configured, locked, description, toggle } = useTsubasa()
  return (
    <div className="focus-row">
      <Link to="/profile" className="focus-copy">
        <strong>{t('layout.focus.ts')}</strong>
        <small aria-live="polite">{description}</small>
      </Link>
      <Switch
        checked={enabled}
        disabled={(!configured && !enabled) || locked}
        onChange={toggle}
        slotProps={{ input: { 'aria-label': t('layout.focus.ts') } }}
      />
    </div>
  )
}

export function TsubasaFiles() {
  const { t } = useTranslation()
  const { data, enabled, locked, description, choose } = useTsubasa()
  return (
    <section className="focus-files">
      <h2>
        {t('layout.focus.ts')}
        <small aria-live="polite">{description}</small>
      </h2>
      <div>
        {(['config', 'client'] as const).map((key) => (
          <button
            key={key}
            type="button"
            disabled={enabled || locked}
            onClick={() => choose(key === 'client')}
          >
            {t(`layout.focus.${key}`)}
            <span>{data?.[key] || t('layout.focus.choose')}</span>
            <ChevronRightRounded fontSize="small" />
          </button>
        ))}
      </div>
    </section>
  )
}
