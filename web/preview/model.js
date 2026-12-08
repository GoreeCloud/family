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
const api=Object.freeze({fixtures,select,related,KINDS,TITLES,validDay,shiftDay,weekDays,makeRecord,reviseRecord});
if(typeof module==="object"&&module.exports)module.exports=api;else root.FamilyPreview=api;
})(globalThis);
