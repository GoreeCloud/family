const {test}=require("node:test");const assert=require("node:assert/strict");const m=require("./model.js");
test("all fictional rows ordered",()=>{const r=m.select();assert.equal(r.length,8);assert.equal(r[0].id,"a2");});
test("child A includes shared event, excludes child B",()=>assert.deepEqual(m.select({child:"a"}).map(x=>x.id),["a2","a1","s1","a3","n1"]));
test("child B includes shared event",()=>assert.deepEqual(m.select({child:"b"}).map(x=>x.id),["b1","s1","b2","n2"]));
test("calendar and task filters",()=>{assert.equal(m.select({view:"calendar"}).length,4);assert.equal(m.select({view:"tasks"}).length,2);});
test("search is case insensitive",()=>assert.deepEqual(m.select({query:"LIBRARY"}).map(x=>x.id),["b1","b2"]));
test("invalid scope fails closed",()=>assert.deepEqual(m.select({child:"unknown"}),[]));
test("related records scoped to current filter",()=>{const r=m.fixtures.find(x=>x.id==="a1");assert.equal(m.related(r,"a").length,2);assert.equal(m.related(r,"b").length,0);});
test("fixtures immutable",()=>{assert.ok(Object.isFrozen(m.fixtures));assert.ok(Object.isFrozen(m.fixtures[0].children));});
