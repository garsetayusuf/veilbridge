import assert from 'node:assert/strict'
import { test } from 'node:test'

import { ApiError, classifyError } from './api.ts'

test('classifyError names the real failure', () => {
  assert.equal(classifyError(new ApiError(401, 'unauthorized')), 'unauthorized')
  assert.equal(classifyError(new ApiError(403, 'forbidden')), 'forbidden')
  assert.equal(classifyError(new ApiError(503, 'daemon not running')), 'offline')
  assert.equal(classifyError(new ApiError(500, 'internal error')), 'error')
  assert.equal(classifyError(new TypeError('Failed to fetch')), 'unreachable')
  assert.equal(classifyError(new Error('not JSON')), 'error')
})
