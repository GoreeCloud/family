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

test("appointment plan dates and fixed steps",()=>{const p=m.visitPlan(m.fixtures[0]);assert.deepEqual(p.map(x=>[x.kind,x.day]),[["Reminder","2026-12-07"],["Note","2026-12-08"],["Task","2026-12-09"]]);assert.equal(m.visitPlan(m.fixtures[2]).length,0);});
test("linked workflow creation preserves scope and reciprocal links",()=>{const a=m.fixtures[0];const next=m.addVisitStep(m.fixtures,a.id,"prepare");const added=next.at(-1);assert.deepEqual(added.children,a.children);assert.deepEqual(added.links,[a.id]);assert.ok(next.find(x=>x.id===a.id).links.includes(added.id));assert.equal(m.related(added,"a",next)[0].id,a.id);assert.equal(m.related(added,"b",next).length,0);assert.equal(m.fixtures.length,8);});
test("shared appointment steps inherit every child",()=>{const a=m.makeRecord({kind:"Appointment",title:"Practice appointment",scope:"both",day:"2026-12-09",time:""},"demo-1");const next=m.addVisitStep([...m.fixtures,a],a.id,"followup");assert.deepEqual(next.at(-1).children,["a","b"]);});
test("duplicate and unknown steps rejected",()=>{const next=m.addVisitStep(m.fixtures,"a1","prepare");assert.equal(m.addVisitStep(next,"a1","prepare"),null);assert.equal(m.addVisitStep(next,"a1","unknown"),null);assert.equal(m.addVisitStep(next,"b1","prepare"),null);assert.equal(m.addVisitStep(next,"missing","prepare"),null);});
test("out-of-range workflow dates rejected",()=>{const a=m.makeRecord({kind:"Appointment",title:"Practice appointment",scope:"a",day:"2026-01-01",time:""},"demo-1");assert.equal(m.addVisitStep([...m.fixtures,a],a.id,"prepare"),null);});
test("workflow tracks created and completed separately",()=>{let s=m.addVisitStep(m.fixtures,"a1","prepare");s=m.addVisitStep(s,"a1","followup");const a=s.find(r=>r.id==="a1");assert.deepEqual(m.visitProgress(a,s,new Set(["a1-visit-followup"])),{created:2,completed:1,total:3});});
test("workflow refuses capacity exhaustion",()=>{const source=[...m.fixtures,...Array.from({length:56},(_,i)=>({...m.fixtures[2],id:"fill-"+i}))];assert.equal(m.addVisitStep(source,"a1","followup"),null);});
test("rescheduling appointment does not silently move linked steps",()=>{let s=m.addVisitStep(m.fixtures,"a1","prepare");const a=s.find(r=>r.id==="a1");const changed=m.reviseRecord(a,"2026-12-15","09:00");s=s.map(r=>r.id===a.id?changed:r);const step=m.visitPlan(changed,s)[0];assert.equal(step.day,"2026-12-14");assert.equal(step.existing.day,"2026-12-07");});

test("timeline newest and oldest order",()=>{assert.equal(m.timeline()[0].id,"n2");assert.equal(m.timeline({order:"oldest"})[0].id,"a2");});
test("timeline type and child intersection",()=>{assert.deepEqual(m.timeline({child:"a",kind:"Event"}).map(r=>r.id),["s1"]);assert.deepEqual(m.timeline({child:"b",kind:"Appointment"}),[]);});
test("timeline search and invalid filters",()=>{assert.deepEqual(m.timeline({query:"library",order:"oldest"}).map(r=>r.id),["b1","b2"]);assert.deepEqual(m.timeline({kind:"Identity"}),[]);assert.deepEqual(m.timeline({order:"invalid"}),[]);});
test("briefing separates daily and next seven days",()=>{const b=m.briefing();assert.deepEqual(b.scheduled.map(r=>r.id),["a2","a1"]);assert.deepEqual(b.upcoming.map(r=>r.id),["b1","s1","a3","b2"]);assert.equal(b.due.length,0);assert.equal(b.overdue.length,0);});
test("briefing child filtering precedes grouping",()=>{const b=m.briefing({child:"b"});assert.equal(b.scheduled.length,0);assert.deepEqual(b.upcoming.map(r=>r.id),["b1","s1","b2"]);assert.ok(Object.values(m.briefing({child:"invalid"})).every(a=>a.length===0));});
test("briefing completed tasks excluded from overdue and upcoming",()=>{const b=m.briefing({day:"2026-12-13"},m.fixtures,new Set(["a3"]));assert.deepEqual(b.overdue.map(r=>r.id),["b2"]);assert.deepEqual(b.notes.map(r=>r.id),["n1"]);assert.equal(m.briefing({},m.fixtures,new Set(["a3","b2"])).upcoming.length,2);});
test("briefing due versus overdue boundaries",()=>{const b=m.briefing({day:"2026-12-12"});assert.deepEqual(b.due.map(r=>r.id),["b2"]);assert.deepEqual(b.overdue.map(r=>r.id),["a3"]);});
test("briefing tracks linked generated records and respects query",()=>{let source=m.addVisitStep(m.fixtures,"a1","followup");assert.deepEqual(m.briefing({child:"a",day:"2026-12-09",query:"follow-up"},source).due.map(r=>r.id),["a1-visit-followup"]);assert.equal(m.briefing({child:"b",day:"2026-12-09",query:"follow-up"},source).due.length,0);});
test("briefing invalid date fails closed",()=>assert.ok(Object.values(m.briefing({day:"2026-02-30"})).every(a=>a.length===0)));
test("briefing source is not mutated",()=>{const before=m.fixtures.map(x=>x.id);m.timeline();m.briefing();assert.deepEqual(m.fixtures.map(x=>x.id),before);});
