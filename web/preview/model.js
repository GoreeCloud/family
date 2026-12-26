/* SPDX-License-Identifier: AGPL-3.0-or-later */
(function(root){
"use strict";
const fixtures=Object.freeze([
{id:"a1",kind:"Appointment",children:["a"],day:"2026-12-08",time:"09:30",title:"Routine checkup",detail:"Fictional appointment for Child A.",links:["a2","a3"]},
{id:"a2",kind:"Reminder",children:["a"],day:"2026-12-08",time:"08:00",title:"Prepare appointment checklist",detail:"Bring the fictional checklist.",links:["a1"]},
{id:"b1",kind:"Event",children:["b"],day:"2026-12-09",time:"15:00",title:"Library afternoon",detail:"Fictional reading activity.",links:["b2"]},
{id:"s1",kind:"Event",children:["a","b"],day:"2026-12-10",time:"17:00",title:"Family game evening",detail:"A shared fictional event.",links:[]},
{id:"a3",kind:"Task",children:["a"],day:"2026-12-11",time:"12:00",title:"Finish school checklist",detail:"Fictional follow-up task.",links:["a1"]},
{id:"b2",kind:"Task",children:["b"],day:"2026-12-12",time:"10:00",title:"Return library books",detail:"Fictional task for Child B.",links:["b1"]},
{id:"n1",kind:"Note",children:["a"],day:"2026-12-13",time:"",title:"Reading ideas",detail:"Fictional note: choose a new story together.",links:[]},
{id:"n2",kind:"Note",children:["b"],day:"2026-12-14",time:"",title:"Weekend activity ideas",detail:"Fictional note: outdoor activities.",links:[]}
].map(x=>Object.freeze({...x,children:Object.freeze(x.children),links:Object.freeze(x.links)})));
const KINDS=Object.freeze(["Appointment","Event","Reminder","Task","Note"]);
const TITLES=Object.freeze({
Appointment:["Practice appointment","Fictional consultation"],Event:["Practice family outing","Fictional school event"],
Reminder:["Practice preparation reminder","Fictional checklist reminder"],Task:["Practice follow-up task","Fictional household checklist"],
Note:["Practice observation","Fictional activity note"]});
for(const titles of Object.values(TITLES))Object.freeze(titles);
const DAY_MIN="2026-01-01",DAY_MAX="2027-12-31";
function validDay(day){
 if(typeof day!=="string"||!/^\d{4}-\d{2}-\d{2}$/.test(day)||day<DAY_MIN||day>DAY_MAX)return false;
 const date=new Date(day+"T12:00:00Z");return Number.isFinite(date.getTime())&&date.toISOString().slice(0,10)===day;
}
function shiftDay(day,offset){if(!validDay(day)||!Number.isInteger(offset)||Math.abs(offset)>366)return null;const d=new Date(day+"T12:00:00Z");d.setUTCDate(d.getUTCDate()+offset);const next=d.toISOString().slice(0,10);return validDay(next)?next:null;}
function weekDays(start){return Array.from({length:7},(_,i)=>shiftDay(start,i)).filter(Boolean);}
function makeRecord(input,id){
 if(!input||!KINDS.includes(input.kind)||!TITLES[input.kind].includes(input.title)||!["a","b","both"].includes(input.scope)||!validDay(input.day)||typeof input.time!=="string"||!(input.time===""||/^([01]\d|2[0-3]):[0-5]\d$/.test(input.time)))return null;
 if(typeof id!=="string"||!/^demo-[1-9]\d*$/.test(id))return null;
 return Object.freeze({id,kind:input.kind,title:input.title,children:Object.freeze(input.scope==="both"?["a","b"]:[input.scope]),day:input.day,time:input.time,detail:"Fictional practice record. No real family information.",links:Object.freeze([])});
}
function reviseRecord(record,day,time){
 if(!record||!validDay(day)||typeof time!=="string"||!(time===""||/^([01]\d|2[0-3]):[0-5]\d$/.test(time)))return null;
 return Object.freeze({...record,day,time});
}
function select({child="all",view="home",query="",day=null,week=null}={},source=fixtures){
if(!["all","a","b"].includes(child)||!["home","calendar","children","tasks","more"].includes(view))return [];
const q=String(query).slice(0,80).trim().toLowerCase();
const kinds={home:["Appointment","Event","Reminder","Task","Note"],calendar:["Appointment","Event","Reminder"],children:["Appointment","Event","Reminder","Task","Note"],tasks:["Task"],more:["Note"]};
return source.filter(r=>(child==="all"||r.children.includes(child))&&kinds[view].includes(r.kind)&&(!day||r.day===day)&&(!week||week.includes(r.day))&&(!q||r.title.toLowerCase().includes(q)||r.kind.toLowerCase().includes(q))).sort((a,b)=>(a.day+a.time+a.id).localeCompare(b.day+b.time+b.id));
}
function related(record,child,source=fixtures){return source.filter(r=>record.links.includes(r.id)&&(child==="all"||r.children.includes(child)));}
// Fixed fictional appointment workflow. Every generated record inherits all child associations.
const VISIT_STEPS=Object.freeze([
 Object.freeze({key:"prepare",kind:"Reminder",title:"Practice appointment preparation",offset:-1,time:"18:00"}),
 Object.freeze({key:"observe",kind:"Note",title:"Fictional visit observation",offset:0,time:""}),
 Object.freeze({key:"followup",kind:"Task",title:"Practice appointment follow-up",offset:1,time:"09:00"})
]);
function visitPlan(appointment,source=fixtures){
 if(!appointment||appointment.kind!=="Appointment"||!validDay(appointment.day)||!source.includes(appointment))return [];
 return VISIT_STEPS.map(step=>{
  const id=appointment.id+"-visit-"+step.key;
  const existing=source.find(r=>r.id===id&&r.links.includes(appointment.id));
  return Object.freeze({...step,id,day:shiftDay(appointment.day,step.offset),existing:existing??null});
 });
}
function addVisitStep(source,appointmentId,key){
 const appointment=source.find(r=>r.id===appointmentId);
 const plan=visitPlan(appointment,source).find(step=>step.key===key);
 if(!plan||!plan.day||plan.existing||source.length>=64||source.some(r=>r.id===plan.id))return null;
 const record=Object.freeze({id:plan.id,kind:plan.kind,title:plan.title,children:appointment.children,day:plan.day,time:plan.time,detail:"Fictional appointment workflow. No medical information.",links:Object.freeze([appointment.id])});
 const updated=Object.freeze({...appointment,links:Object.freeze([...new Set([...appointment.links,record.id])])});
 return source.map(r=>r.id===appointment.id?updated:r).concat(record);
}
function visitProgress(appointment,source=fixtures,done=new Set()){
 const steps=visitPlan(appointment,source);
 return {created:steps.filter(x=>x.existing).length,completed:steps.filter(x=>x.existing&&x.kind==="Task"&&done.has(x.id)).length,total:steps.length};
}
// Projection only: caller supplies the fictional source. Never an authorization boundary.
function timeline({child="all",query="",kind="all",order="newest"}={},source=fixtures){
 if(!(kind==="all"||KINDS.includes(kind))||!["newest","oldest"].includes(order))return [];
 const rows=select({child,view:"children",query},source).filter(r=>kind==="all"||r.kind===kind);
 return order==="newest"?rows.sort((a,b)=>b.day.localeCompare(a.day)||(a.time||"").localeCompare(b.time||"")||a.id.localeCompare(b.id)):rows;
}
function briefing({child="all",query="",day="2026-12-08"}={},source=fixtures,done=new Set()){
 const empty=()=>({scheduled:[],due:[],overdue:[],notes:[],upcoming:[]});
 if(!validDay(day))return empty();
 const rows=select({child,view:"home",query},source);
 const future=new Set(Array.from({length:7},(_,i)=>shiftDay(day,i+1)).filter(Boolean));
 const isSchedule=r=>["Appointment","Event","Reminder"].includes(r.kind);
 const openTask=r=>r.kind==="Task"&&!done.has(r.id);
 return {
  scheduled:rows.filter(r=>r.day===day&&isSchedule(r)),
  due:rows.filter(r=>r.day===day&&openTask(r)),
  overdue:rows.filter(r=>r.day<day&&openTask(r)),
  notes:rows.filter(r=>r.day===day&&r.kind==="Note"),
  upcoming:rows.filter(r=>future.has(r.day)&&(isSchedule(r)||openTask(r)))
 };
}
// Fictional graph projection. Scope filters are presentation only; the Rust engine
// additionally enforces authorization. Only reciprocal links are considered.
function graph({root,child="all",depth=2,limit=16}={},source=fixtures){
 if(!Number.isInteger(depth)||depth<1||depth>3||!Number.isInteger(limit)||limit<1||limit>32)return null;
 const visible=new Map(select({child,view:"home"},source).map(r=>[r.id,r]));
 if(!visible.has(root))return null;
 const neighbors=id=>[...new Set(visible.get(id).links)].filter(other=>other!==id&&visible.get(other)?.links.includes(id)).sort();
 const seen=new Set([root]),queue=[{record:visible.get(root),distance:0}];
 let truncated=false;
 for(let i=0;i<queue.length;i++){
  const node=queue[i];if(node.distance>=depth)continue;
  for(const id of neighbors(node.record.id)){
   if(seen.has(id))continue;
   if(seen.size>=limit){truncated=true;continue;}
   seen.add(id);queue.push({record:visible.get(id),distance:node.distance+1});
  }
 }
 const edges=[];
 for(const id of [...seen].sort())for(const other of neighbors(id))if(id<other&&seen.has(other))edges.push([id,other]);
 return {nodes:queue,edges,truncated};
}
// Fictional disclosure only. This client model is not an authorization boundary.
const CARD_FIELDS=Object.freeze([
 Object.freeze({key:"label",label:"Display label",value:"Fictional child label"}),
 Object.freeze({key:"contact",label:"Emergency contact",value:"Fictional contact placeholder; no phone number"}),
 Object.freeze({key:"allergy",label:"Allergy summary",value:"Fictional allergy placeholder; status unknown"}),
 Object.freeze({key:"care",label:"Care note",value:"Fictional care-note placeholder; no instructions"})
]);
function emergencyPreview({child,fields,confirmed=false}={}){
 if(!["a","b"].includes(child)||confirmed!==true||!Array.isArray(fields)||!fields.length||fields.length>4||new Set(fields).size!==fields.length||fields.some(key=>!CARD_FIELDS.some(f=>f.key===key)))return null;
 return {child,lines:CARD_FIELDS.filter(f=>fields.includes(f.key))};
}
// Fixed fictional candidates, never actual uploads or extracted medical information.
const DOCUMENTS=Object.freeze([
 Object.freeze({id:"doc-a",child:"a",source:"Fictional appointment letter",kind:"Appointment",title:"Fictional imported appointment",day:"2026-12-16",time:"10:00"}),
 Object.freeze({id:"doc-b",child:"b",source:"Fictional school notice",kind:"Note",title:"Fictional imported school note",day:"2026-12-17",time:""})
]);
function documentInbox(child="all",reviews={}){
 if(!["all","a","b"].includes(child))return [];
 return DOCUMENTS.filter(d=>child==="all"||child===d.child).map(d=>({...d,state:reviews[d.id]?.state??"Pending",revision:reviews[d.id]?.revision??1}));
}
function reviewDocument({id,child,expected,decision,confirmed=false},source,reviews){
 if(confirmed!==true||!["accept","reject"].includes(decision)||!Number.isInteger(expected))return null;
 const candidate=documentInbox(child,reviews).find(d=>d.id===id);
 if(!candidate||candidate.state!=="Pending"||candidate.revision!==expected)return null;
 const recordId="import-"+id;
 if(decision==="accept"&&(source.length>=64||source.some(r=>r.id===recordId)))return null;
 const record=Object.freeze({id:recordId,kind:candidate.kind,title:candidate.title,children:Object.freeze([candidate.child]),day:candidate.day,time:candidate.time,detail:"Source: "+candidate.source+" (human-reviewed fictional candidate).",links:Object.freeze([])});
 return {records:decision==="accept"?source.concat(record):source,reviews:{...reviews,[id]:Object.freeze({state:decision==="accept"?"Accepted":"Rejected",revision:expected+1,record:decision==="accept"?recordId:null})}};
}
const api=Object.freeze({fixtures,select,related,KINDS,TITLES,validDay,shiftDay,weekDays,makeRecord,reviseRecord,visitPlan,addVisitStep,visitProgress,timeline,briefing,graph,CARD_FIELDS,emergencyPreview,DOCUMENTS,documentInbox,reviewDocument});
if(typeof module==="object"&&module.exports)module.exports=api;else root.FamilyPreview=api;
})(globalThis);
