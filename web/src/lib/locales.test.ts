import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'

const localesDir = join(import.meta.dirname, '../locales')
const languages = ['id', 'zh-CN', 'ja', 'es', 'de', 'fr', 'pt-BR']

function keys(value: object, prefix = ''): string[] {
  return Object.entries(value).flatMap(([key, child]) =>
    typeof child === 'object' && child !== null ? keys(child, `${prefix}${key}.`) : [`${prefix}${key}`],
  )
}

function read(language: string): string[] {
  return keys(JSON.parse(readFileSync(join(localesDir, `${language}.json`), 'utf8')))
}

test('every locale has the same keys as English', () => {
  const english = read('en').sort()

  for (const language of languages) {
    assert.deepEqual(read(language).sort(), english, `${language}.json differs from en.json`)
  }
})
