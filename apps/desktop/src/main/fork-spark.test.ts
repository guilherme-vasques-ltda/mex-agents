import assert from 'node:assert/strict'
import { test } from 'node:test'
import { parseSparkVersion } from './fork-spark.ts'

test('Spark CLI: só a versão do comando atravessa para a tela', () => {
  for (const text of ['1.4.3\n', 'spark 1.4.3', 'SparklyRemote version: 1.4.3']) {
    assert.equal(parseSparkVersion(text), '1.4.3')
  }
  for (const text of ['', 'unknown option', 'spark 1.4.3\nconta@example.invalid']) {
    assert.equal(parseSparkVersion(text), null)
  }
})
