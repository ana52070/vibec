import test from 'node:test';
import assert from 'node:assert/strict';
import * as facts from './inspectorFacts.ts';
test('参数与返回值来自签名，模板逗号与默认值不打断参数',()=>{
 assert.deepEqual(facts.signatureFacts('bool parse(int argc, char** argv, const std::vector<int>& values = {})','parse'),{returns:'bool',parameters:['int argc','char** argv','const std::vector<int>& values = {}']});
 assert.deepEqual(facts.signatureFacts('void f(void)','f'),{returns:'void',parameters:[]});
 assert.deepEqual(facts.signatureFacts('incomplete','f'),{parameters:[]});
 assert.deepEqual(facts.signatureFacts('int ns::f(int value)','f'),{returns:'int',parameters:['int value']});
 assert.deepEqual(facts.signatureFacts('Device::Device(int pin)','Device'),{parameters:['int pin']});
 assert.deepEqual(facts.signatureFacts('auto f(int value) -> std::vector<int>','f'),{returns:'std::vector<int>',parameters:['int value']});
 assert.deepEqual(facts.signatureFacts('int f(void (*cb)(int)','f'),{parameters:[]});
});
