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
function select({child="all",view="home",query=""}={}){
if(!["all","a","b"].includes(child)||!["home","calendar","children","tasks","more"].includes(view))return [];
const q=String(query).slice(0,80).trim().toLowerCase();
const kinds={home:["Appointment","Event","Reminder","Task","Note"],calendar:["Appointment","Event","Reminder"],children:["Appointment","Event","Reminder","Task","Note"],tasks:["Task"],more:["Note"]};
return fixtures.filter(r=>(child==="all"||r.children.includes(child))&&kinds[view].includes(r.kind)&&(!q||r.title.toLowerCase().includes(q)||r.kind.toLowerCase().includes(q))).sort((a,b)=>(a.day+a.time+a.id).localeCompare(b.day+b.time+b.id));
}
function related(record,child){return fixtures.filter(r=>record.links.includes(r.id)&&(child==="all"||r.children.includes(child)));}
const api=Object.freeze({fixtures,select,related});
if(typeof module==="object"&&module.exports)module.exports=api;else root.FamilyPreview=api;
})(globalThis);
