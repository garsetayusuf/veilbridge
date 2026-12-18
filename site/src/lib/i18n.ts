import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'

import de from '@/locales/de.json'
import en from '@/locales/en.json'
import es from '@/locales/es.json'
import fr from '@/locales/fr.json'
import id from '@/locales/id.json'
import ja from '@/locales/ja.json'
import ptBR from '@/locales/pt-BR.json'
import zhCN from '@/locales/zh-CN.json'

export const LANGUAGES = [
  { code: 'en', label: 'English' },
  { code: 'id', label: 'Bahasa Indonesia' },
  { code: 'zh-CN', label: '中文' },
  { code: 'ja', label: '日本語' },
  { code: 'es', label: 'Español' },
  { code: 'de', label: 'Deutsch' },
  { code: 'fr', label: 'Français' },
  { code: 'pt-BR', label: 'Português (Brasil)' },
] as const

export const LANGUAGE_STORAGE_KEY = 'vb-site-lang'

if (!i18n.isInitialized) {
  // Always start in English: localStorage and navigator are only read
  // after mount, so SSR and the first client render match.
  void i18n.use(initReactI18next).init({
    resources: {
      en: { translation: en },
      id: { translation: id },
      'zh-CN': { translation: zhCN },
      ja: { translation: ja },
      es: { translation: es },
      de: { translation: de },
      fr: { translation: fr },
      'pt-BR': { translation: ptBR },
    },
    lng: 'en',
    fallbackLng: 'en',
    supportedLngs: LANGUAGES.map((language) => language.code),
    interpolation: { escapeValue: false },
  })
}

export default i18n
