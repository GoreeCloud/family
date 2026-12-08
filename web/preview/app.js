/* SPDX-License-Identifier: AGPL-3.0-or-later */
"use strict";
const $=id=>document.getElementById(id);
const model=globalThis.FamilyPreview;
const state={child:"all",view:"home",query:"",selected:null,done:new Set(),dark:false};
const headings={home:["Family overview","YOUR WEEK AT A GLANCE","Upcoming"],calendar:["Calendar","SCHEDULE","Appointments & events"],children:["Children","CHILD-SCOPED WORKSPACE","Child records"],tasks:["Tasks","ACTION LIST","Things to do"],more:["More","PRIVATE WORKSPACE","Notes"]};
const icons={Appointment:"✚",Event:"▦",Reminder:"◷",Task:"✓",Note:"≡"};
function el(tag,cls,text){const n=document.createElement(tag);if(cls)n.className=cls;if(text!==undefined)n.textContent=text;return n;}
function dateText(day){return new Intl.DateTimeFormat("en-US",{weekday:"short",month:"short",day:"numeric",timeZone:"UTC"}).format(new Date(day+"T12:00:00Z"));}
function profileText(r){return r.children.length===2?"Both children":r.children[0]==="a"?"Child A":"Child B";}
function renderDetail(records){
const detail=$("detail");detail.replaceChildren();
const r=records.find(x=>x.id===state.selected);
if(!r){state.selected=null;detail.append(el("p","muted","Choose a record to see its context and related records."));return;}
detail.append(el("span","kind",r.kind),el("h3","",r.title),el("p","muted",profileText(r)+" · "+dateText(r.day)+(r.time?" · "+r.time:"")),el("p","",r.detail));
if(r.kind==="Task"){const b=el("button","action",state.done.has(r.id)?"Mark incomplete":"Mark complete");b.type="button";b.addEventListener("click",()=>{if(state.done.has(r.id))state.done.delete(r.id);else state.done.add(r.id);render();$("detail").querySelector(".action")?.focus();});detail.append(b);}
const related=model.related(r,state.child);
if(related.length){detail.append(el("h3","related-heading","Related records"));for(const x of related)detail.append(el("p","related",x.kind+" · "+x.title));}
}
function render(){
const records=model.select(state);const [heading,kicker,title]=headings[state.view];
$("heading").textContent=heading;$("section-kicker").textContent=kicker;$("section-title").textContent=title;
$("count").textContent=records.length+" visible "+(records.length===1?"record":"records");
for(const b of $("nav").querySelectorAll("button")){if(b.dataset.view===state.view)b.setAttribute("aria-current","page");else b.removeAttribute("aria-current");}
for(const b of $("scope").querySelectorAll("button"))b.setAttribute("aria-pressed",String(b.dataset.child===state.child));
const list=$("records");list.replaceChildren();let last="";
for(const r of records){
if(r.day!==last){list.append(el("h3","day",dateText(r.day)));last=r.day;}
const b=el("button","record "+(state.done.has(r.id)?"done":""));b.type="button";b.dataset.record=r.id;b.setAttribute("aria-pressed",String(state.selected===r.id));
const icon=el("span","record-icon "+r.kind.toLowerCase(),icons[r.kind]);icon.setAttribute("aria-hidden","true");
const description=el("span","record-text");description.append(el("strong","",r.title),el("span","muted",r.kind+" · "+profileText(r)+(state.done.has(r.id)?" · Complete":"")));
b.append(icon,description,el("span","time",r.time||"All day"));
b.addEventListener("click",()=>{state.selected=r.id;render();list.querySelector('[data-record="'+r.id+'"]')?.focus();});list.append(b);
}
if(!records.length)list.append(el("p","empty","No fictional records match these filters."));
const extra=$("extras");extra.replaceChildren();extra.hidden=state.view!=="more";
if(!extra.hidden)extra.append(el("h3","","Planned private modules"),el("p","muted","Health history, injury records, identity vault, documents and life timeline are not available in this preview."));
renderDetail(records);
}
$("nav").addEventListener("click",e=>{const b=e.target.closest("button[data-view]");if(b){state.view=b.dataset.view;state.selected=null;render();}});
$("scope").addEventListener("click",e=>{const b=e.target.closest("button[data-child]");if(b){state.child=b.dataset.child;state.selected=null;render();}});
$("search").addEventListener("input",e=>{state.query=e.target.value;state.selected=null;render();});
$("theme").addEventListener("click",()=>{state.dark=!state.dark;document.documentElement.dataset.gcTheme=state.dark?"dark":"light";$("theme").setAttribute("aria-pressed",String(state.dark));$("theme").textContent=state.dark?"Light mode":"Dark mode";});
render();
