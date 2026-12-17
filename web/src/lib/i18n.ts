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

/** Names are the languages' own - no flags, no translated language names. */
export const languages = [
  { code: 'en', label: 'English' },
  { code: 'id', label: 'Bahasa Indonesia' },
  { code: 'zh-CN', label: '简体中文' },
  { code: 'ja', label: '日本語' },
  { code: 'es', label: 'Español' },
  { code: 'de', label: 'Deutsch' },
  { code: 'fr', label: 'Français' },
  { code: 'pt-BR', label: 'Português (BR)' },
] as const

export type Lang = (typeof languages)[number]['code']

const storageKey = 'vb-lang'

function isLang(value: string | null): value is Lang {
  return languages.some((language) => language.code === value)
}

function storedLang(): Lang | null {
  try {
    const value = localStorage.getItem(storageKey)
    return isLang(value) ? value : null
  } catch {
    return null
  }
}

function browserLang(): Lang {
  const tag = (typeof navigator === 'undefined' ? 'en' : navigator.language).toLowerCase()
  if (tag.startsWith('id')) return 'id'
  if (tag.startsWith('zh')) return 'zh-CN'
  if (tag.startsWith('ja')) return 'ja'
  if (tag.startsWith('es')) return 'es'
  if (tag.startsWith('de')) return 'de'
  if (tag.startsWith('fr')) return 'fr'
  if (tag.startsWith('pt')) return 'pt-BR'
  return 'en'
}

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
  lng: storedLang() ?? browserLang(),
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
})

export function setLang(lang: Lang): void {
  void i18n.changeLanguage(lang)
  if (typeof document !== 'undefined') document.documentElement.lang = lang
  try {
    localStorage.setItem(storageKey, lang)
  } catch {
    // Private mode can deny storage; the choice lasts for this visit.
  }
}

if (typeof document !== 'undefined') document.documentElement.lang = i18n.language

export default i18n
