import assert from 'node:assert/strict'
import { test } from 'node:test'

import { formatUptime, formatUptimeCompact } from './uptime.ts'

test('formatUptime keeps the two most significant units', () => {
  assert.equal(formatUptime(0), '0 s')
  assert.equal(formatUptime(59), '59 s')
  assert.equal(formatUptime(90), '1 m 30 s')
  assert.equal(formatUptime(3_600), '1 h 0 m')
  assert.equal(formatUptime(90_061), '1 d 1 h')
  assert.equal(formatUptime(-5), '0 s')
})

test('formatUptimeCompact keeps units tight', () => {
  assert.equal(formatUptimeCompact(0), '0s')
  assert.equal(formatUptimeCompact(59), '59s')
  assert.equal(formatUptimeCompact(90), '1m 30s')
  assert.equal(formatUptimeCompact(6_780), '1h 53m')
  assert.equal(formatUptimeCompact(90_061), '1d 1h')
  assert.equal(formatUptimeCompact(-5), '0s')
})
