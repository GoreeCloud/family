const {test}=require("node:test");const assert=require("node:assert/strict");const m=require("./model.js");
test("all fictional rows ordered",()=>{const r=m.select();assert.equal(r.length,8);assert.equal(r[0].id,"a2");});
test("child A includes shared event, excludes child B",()=>assert.deepEqual(m.select({child:"a"}).map(x=>x.id),["a2","a1","s1","a3","n1"]));
test("child B includes shared event",()=>assert.deepEqual(m.select({child:"b"}).map(x=>x.id),["b1","s1","b2","n2"]));
test("calendar and task filters",()=>{assert.equal(m.select({view:"calendar"}).length,4);assert.equal(m.select({view:"tasks"}).length,2);});
test("search is case insensitive",()=>assert.deepEqual(m.select({query:"LIBRARY"}).map(x=>x.id),["b1","b2"]));
test("invalid scope fails closed",()=>assert.deepEqual(m.select({child:"unknown"}),[]));
test("related records scoped to current filter",()=>{const r=m.fixtures.find(x=>x.id==="a1");assert.equal(m.related(r,"a").length,2);assert.equal(m.related(r,"b").length,0);});
test("fixtures immutable",()=>{assert.ok(Object.isFrozen(m.fixtures));assert.ok(Object.isFrozen(m.fixtures[0].children));});

test("valid day and leap handling",()=>{assert.equal(m.validDay("2026-02-29"),false);assert.equal(m.validDay("2027-04-31"),false);assert.equal(m.validDay("2026-12-08"),true);assert.equal(m.validDay("2028-01-01"),false);});
test("week crosses month and year",()=>assert.deepEqual(m.weekDays("2026-12-29"),["2026-12-29","2026-12-30","2026-12-31","2027-01-01","2027-01-02","2027-01-03","2027-01-04"]));
test("day and week filter before result",()=>{assert.deepEqual(m.select({view:"calendar",day:"2026-12-08"}).map(r=>r.id),["a2","a1"]);assert.equal(m.select({view:"calendar",week:["2026-12-09"]}).length,1);});
const draft={kind:"Task",title:"Practice follow-up task",scope:"both",day:"2026-12-08",time:"12:00"};
test("practice record uses fixed vocabulary",()=>{const r=m.makeRecord(draft,"demo-1");assert.ok(Object.isFrozen(r));assert.deepEqual(r.children,["a","b"]);assert.equal(m.makeRecord({...draft,title:"arbitrary"},"demo-1"),null);});
test("bad practice inputs rejected",()=>{for(const change of [{kind:"Health"},{scope:"unknown"},{day:"2026-02-29"},{time:"24:00"}])assert.equal(m.makeRecord({...draft,...change},"demo-1"),null);assert.equal(m.makeRecord(draft,"a1"),null);});
test("rescheduling preserves original and links",()=>{const r=m.fixtures[0];const next=m.reviseRecord(r,"2026-12-15","");assert.equal(next.day,"2026-12-15");assert.equal(r.day,"2026-12-08");assert.equal(next.links,r.links);assert.equal(m.reviseRecord(r,"2027-02-30",""),null);});
test("ephemeral source includes practice records without mutating fixtures",()=>{const r=m.makeRecord(draft,"demo-1");assert.equal(m.select({view:"tasks"},[...m.fixtures,r]).length,3);assert.equal(m.select({view:"tasks"}).length,2);});
