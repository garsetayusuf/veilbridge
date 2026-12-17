import assert from 'node:assert/strict'
import { test } from 'node:test'

import { formatUptime } from './uptime.ts'

test('formatUptime keeps the two most significant units', () => {
  assert.equal(formatUptime(0), '0s')
  assert.equal(formatUptime(59), '59s')
  assert.equal(formatUptime(90), '1m 30s')
  assert.equal(formatUptime(3_600), '1h 0m')
  assert.equal(formatUptime(90_061), '1d 1h')
  assert.equal(formatUptime(-5), '0s')
})
