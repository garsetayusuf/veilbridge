import assert from 'node:assert/strict'
import { test } from 'node:test'

import { formatUptime } from './uptime.ts'

test('formatUptime keeps the two most significant units', () => {
  assert.equal(formatUptime(0), '0 s')
  assert.equal(formatUptime(59), '59 s')
  assert.equal(formatUptime(90), '1 m 30 s')
  assert.equal(formatUptime(3_600), '1 h 0 m')
  assert.equal(formatUptime(90_061), '1 d 1 h')
  assert.equal(formatUptime(-5), '0 s')
})
