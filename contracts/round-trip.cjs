const { deepStrictEqual, throws } = require('node:assert/strict')
const { readFileSync } = require('node:fs')
const { decodeContract } = require(process.argv[2])

function read(path) {
  return JSON.parse(readFileSync(path, 'utf8'))
}

const schema = read('contracts/kcp-v0.schema.json')
const golden = read('fixtures/contracts/golden.json')
for (const { type, value } of golden) {
  const decoded = decodeContract(schema, type, value)
  deepStrictEqual(JSON.parse(JSON.stringify(decoded)), value, type)
}

const original = golden[0].value
const extended = { ...original, future: 1, params: { ...original.params, future: true } }
deepStrictEqual(decodeContract(schema, 'Command', extended), original)
throws(() => decodeContract(schema, 'Command', {
  ...original, params: { ...original.params, schema: '1.0' },
}), /Unexpected string format/)
throws(() => decodeContract(schema, 'Command', { ...original, method: 'run.rewind' }), /Missing step/)
throws(() => decodeContract(schema, 'ErrorData', { kind: 'stale_revision' }), /Missing current_rev/)

const run = read('fixtures/contracts/run-replay.json')
for (const step of run.steps) {
  decodeContract(schema, 'Command', step.command)
  decodeContract(schema, 'error' in step.response ? 'ErrorResponse' : 'SuccessResponse', step.response)
  for (const event of step.committed ?? step.replayed) decodeContract(schema, 'Event', event)
}
const provider = read('fixtures/contracts/provider-quota.json')
for (const call of provider.calls) {
  decodeContract(schema, 'ProviderAdapter', call.request)
  for (const event of call.events ?? []) decodeContract(schema, 'ProviderEvent', event)
}
console.log(`TypeScript round-tripped ${golden.length} golden fixtures and validated both scenarios`)
