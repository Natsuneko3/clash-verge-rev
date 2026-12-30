import getSystem from '@/utils/get-system'
const OS = getSystem()

export const defaultTheme = {
  primary_color: '#007AFF',
  secondary_color: '#246683',
  primary_text: '#1B1D22',
  secondary_text: '#565E6D',
  info_color: '#007AFF',
  error_color: '#C6322B',
  warning_color: '#995000',
  success_color: '#087845',
  background_color: '#F5F6F8',
  surface_color: '#FFFFFF',
  font_family: `-apple-system, BlinkMacSystemFont, "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", Roboto, "Helvetica Neue", Arial, sans-serif, "Apple Color Emoji"${
    OS === 'windows' ? ', twemoji mozilla' : ''
  }`,
}

export const defaultDarkTheme = {
  ...defaultTheme,
  primary_color: '#2997FF',
  secondary_color: '#83C6E4',
  primary_text: '#FFFFFF',
  background_color: '#0B0C0F',
  surface_color: '#14171D',
  secondary_text: '#BCC1CB',
  info_color: '#2997FF',
  error_color: '#FF453A',
  warning_color: '#FFB453',
  success_color: '#30D158',
}
