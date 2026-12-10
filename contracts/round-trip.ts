import type { ContractTypes } from './generated/kcp.js'

interface Schema {
  $ref?: string
  $defs?: Record<string, Schema>
  type?: 'object' | 'string' | 'boolean' | 'integer' | 'array'
  const?: string
  enum?: string[]
  minimum?: number
  maximum?: number
  minLength?: number
  pattern?: string
  properties?: Record<string, Schema>
  required?: string[]
  items?: Schema
  if?: Schema
  then?: Schema
  allOf?: Schema[]
}

function isObject(input: unknown): input is Record<string, unknown> {
  return typeof input === 'object' && input !== null && !Array.isArray(input)
}

function decode(schema: Schema, input: unknown, definitions: Record<string, Schema>): unknown {
  if (schema.$ref !== undefined) {
    const reference = definitions[schema.$ref.slice('#/$defs/'.length)]
    if (!reference) throw new Error(`Unknown reference ${schema.$ref}`)
    return decode(reference, input, definitions)
  }
  if (schema.const !== undefined && input !== schema.const) throw new Error('Unexpected constant')
  if (schema.enum && (typeof input !== 'string' || !schema.enum.includes(input))) {
    throw new Error('Unexpected enum value')
  }
  if (schema.type === 'string') {
    if (typeof input !== 'string') throw new Error('Expected string')
    if (schema.minLength !== undefined && input.length < schema.minLength) throw new Error('String too short')
    if (schema.pattern && !new RegExp(schema.pattern).test(input)) throw new Error('Unexpected string format')
  }
  if (schema.type === 'boolean' && typeof input !== 'boolean') throw new Error('Expected boolean')
  if (schema.type === 'integer') {
    if (typeof input !== 'number' || !Number.isSafeInteger(input) ||
        input < (schema.minimum ?? -Infinity) || input > (schema.maximum ?? Infinity)) {
      throw new Error('Expected bounded safe integer')
    }
  }
  if (schema.type === 'array') {
    if (!Array.isArray(input) || !schema.items) throw new Error('Expected array with item schema')
    const items = schema.items
    return input.map(value => decode(items, value, definitions))
  }
  if (schema.type === 'object' || schema.properties || schema.required) {
    if (!isObject(input)) throw new Error('Expected object')
    for (const name of schema.required ?? []) {
      if (!Object.hasOwn(input, name)) throw new Error(`Missing ${name}`)
    }
  }
  for (const subschema of schema.allOf ?? []) decode(subschema, input, definitions)
  if (schema.if && schema.then) {
    let matches = true
    try {
      decode(schema.if, input, definitions)
    } catch {
      matches = false
    }
    if (matches) decode(schema.then, input, definitions)
  }
  if (isObject(input) && schema.properties) {
    return Object.fromEntries(Object.entries(schema.properties)
      .filter(([name]) => Object.hasOwn(input, name))
      .map(([name, property]) => [name, decode(property, input[name], definitions)]))
  }
  return input
}

export function decodeContract<Name extends keyof ContractTypes>(
  root: Schema, name: Name, input: unknown,
): ContractTypes[Name] {
  const definition = root.$defs?.[name]
  if (!root.$defs || !definition) throw new Error(`Unknown contract ${name}`)
  return decode(definition, input, root.$defs) as ContractTypes[Name]
}
