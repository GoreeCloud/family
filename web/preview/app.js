/* SPDX-License-Identifier: AGPL-3.0-or-later */
"use strict";
const $=id=>document.getElementById(id);
const model=globalThis.FamilyPreview;
const state={child:"all",view:"home",query:"",selected:null,done:new Set(),dark:false,weekStart:"2026-12-08",day:null,records:[...model.fixtures],sequence:1,editing:null,briefDay:"2026-12-08",timelineKind:"all",timelineOrder:"newest",graphDepth:2,inboxReviews:{}};
const headings={home:["Family overview","YOUR WEEK AT A GLANCE","Upcoming"],calendar:["Calendar","SCHEDULE","Appointments & events"],children:["Children","CHILD-SCOPED WORKSPACE","Life Timeline"],tasks:["Tasks","ACTION LIST","Things to do"],more:["More","PRIVATE WORKSPACE","Notes"]};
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
const edit=el("button","quiet edit-record","Reschedule");edit.type="button";edit.addEventListener("click",()=>openRecord(r));detail.append(edit);
if(r.kind==="Appointment"){
 const plan=el("section","visit-plan");plan.append(el("h3","","Appointment workspace"),el("p","muted","Prepare, observe and follow up using fictional linked records."));
 const progress=model.visitProgress(r,state.records,state.done);plan.append(el("p","visit-progress",progress.created+" of "+progress.total+" linked steps created"));
 for(const step of model.visitPlan(r,state.records)){
  const row=el("div","visit-step");const info=el("div","visit-info");info.append(el("strong","",step.title),el("span","muted",step.existing?dateText(step.existing.day):step.day?dateText(step.day):"Outside demo date range"));if(step.existing&&step.day!==step.existing.day)info.append(el("span","muted","Date differs from current appointment plan; review manually."));row.append(info);
  if(step.existing)row.append(el("span","visit-status",state.done.has(step.id)?"Complete":"Linked"));
  else{
   const b=el("button","quiet","Add");b.type="button";b.disabled=!step.day||state.records.length>=64;b.setAttribute("aria-label","Add "+step.title);
   b.addEventListener("click",()=>{const next=model.addVisitStep(state.records,r.id,step.key);if(!next)return;state.records=next;$("feedback").textContent="Fictional step linked.";render();$("detail").querySelector(".visit-plan h3")?.focus();});row.append(b);
  }
  plan.append(row);
 }
 plan.querySelector("h3").tabIndex=-1;detail.append(plan);
}
const graph=model.graph({root:r.id,child:state.child,depth:state.graphDepth,limit:16},state.records);
if(graph){
 const section=el("section","knowledge-graph");section.append(el("h3","","Family Knowledge Graph"),el("p","muted","Explore explicitly linked fictional records in this child view."));
 const label=el("label","graph-depth-label","Relationship depth");const depth=el("select","graph-depth");depth.id="graph-depth";
 for(const n of [1,2,3]){const option=el("option","",n===1?"Direct links":n+" levels");option.value=String(n);depth.append(option);}
 depth.value=String(state.graphDepth);depth.addEventListener("change",()=>{state.graphDepth=Number(depth.value);render();$("graph-depth")?.focus();});label.append(depth);section.append(label);
 const other=graph.nodes.filter(n=>n.distance>0);
 section.append(el("p","muted",other.length+" linked records · "+graph.edges.length+" visible connections"));
 if(!other.length)section.append(el("p","muted","No linked records in this view."));
 for(const node of other){
  const b=el("button","graph-node");b.type="button";b.append(el("strong","",node.record.title),el("span","muted",node.record.kind+" · "+profileText(node.record)+" · "+(node.distance===1?"Direct":node.distance+" links away")));
  b.addEventListener("click",()=>{state.view="home";state.query="";$("search").value="";state.selected=node.record.id;render();[...$("records").querySelectorAll("[data-record]")].find(x=>x.dataset.record===node.record.id)?.focus();});
  section.append(b);
 }
 if(graph.truncated)section.append(el("p","muted","More visible connections exist. Explore another record to continue."));
 detail.append(section);
}
}
function renderCalendar(){
const panel=$("calendar-strip");panel.hidden=state.view!=="calendar";if(panel.hidden)return;
const days=model.weekDays(state.weekStart);$("week-label").textContent=dateText(days[0])+" – "+dateText(days.at(-1));
$("prev-week").disabled=!model.shiftDay(state.weekStart,-7);$("next-week").disabled=!model.shiftDay(state.weekStart,7);
$("all-week").setAttribute("aria-pressed",String(state.day===null));
const grid=$("week-days");grid.replaceChildren();
for(const day of days){
 const b=el("button","week-day");b.type="button";b.dataset.day=day;b.setAttribute("aria-pressed",String(state.day===day));
 const count=model.select({child:state.child,view:"calendar",day,query:state.query},state.records).length;
 b.append(el("span","",dateText(day).split(",")[0]),el("strong","",day.slice(-2)),el("span","day-count",String(count)));
 b.setAttribute("aria-label",dateText(day)+", "+count+" visible records");
 b.addEventListener("click",()=>{state.day=state.day===day?null:day;state.selected=null;render();grid.querySelector('[data-day="'+day+'"]')?.focus();});grid.append(b);
}
}
function renderBriefing(){
 const panel=$("briefing");panel.hidden=state.view!=="home";if(panel.hidden)return;
 $("briefing-date").textContent=dateText(state.briefDay)+" · Fictional reference date";
 $("briefing-prev").disabled=!model.shiftDay(state.briefDay,-1);$("briefing-next").disabled=!model.shiftDay(state.briefDay,1);
 const data=model.briefing({child:state.child,query:state.query,day:state.briefDay},state.records,state.done);
 const groups=$("briefing-groups");groups.replaceChildren();
 for(const [key,label] of [["scheduled","Scheduled today"],["due","Tasks due today"],["overdue","Overdue tasks"],["notes","Notes today"],["upcoming","Next seven days"]]){
  const group=el("section","briefing-group");const title=el("h3","",label+" ("+data[key].length+")");group.append(title);
  if(!data[key].length)group.append(el("p","muted","Nothing in this view."));
  for(const record of data[key].slice(0,3)){
   const button=el("button","briefing-record");button.type="button";button.append(el("strong","",record.title),el("span","muted",dateText(record.day)+(record.time?" · "+record.time:"")+" · "+profileText(record)));
   button.addEventListener("click",()=>{state.selected=record.id;render();const target=[...$("records").querySelectorAll("[data-record]")].find(b=>b.dataset.record===record.id);target?.focus();});group.append(button);
  }
  if(data[key].length>3)group.append(el("p","muted","See all matching records in the agenda below."));
  groups.append(group);
 }
}
let cardTimer=null;
function clearCard(reset=false){
 if(cardTimer!==null){clearTimeout(cardTimer);cardTimer=null;}
 $("card-output").replaceChildren();$("card-output").hidden=true;
 if(reset)for(const box of $("card-options").querySelectorAll("input"))box.checked=false;
 $("card-reveal").disabled=!["a","b"].includes(state.child)||!$("card-options").querySelector("input:checked");
}
function renderEmergency(){
 const panel=$("emergency-section");panel.hidden=state.view!=="more";
 clearCard(panel.hidden);
 $("card-fields").disabled=!["a","b"].includes(state.child);
 $("card-scope").textContent=state.child==="all"?"Select Child A or Child B above.":(state.child==="a"?"Child A":"Child B")+" · fictional selection";
}
for(const f of model.CARD_FIELDS){
 const label=el("label","card-option"),box=el("input");box.type="checkbox";box.value=f.key;
 label.append(box,el("span","",f.label));$("card-options").append(label);
 box.addEventListener("change",()=>clearCard());
}
$("card-clear").addEventListener("click",()=>clearCard(true));
$("card-reveal").addEventListener("click",()=>{
 const fields=[...$("card-options").querySelectorAll("input:checked")].map(b=>b.value);
 const preview=model.emergencyPreview({child:state.child,fields,confirmed:true});
 clearCard();if(!preview||state.view!=="more")return;
 const out=$("card-output");out.append(el("h3","","Fictional disclosure preview"),el("p","muted",preview.child==="a"?"Child A":"Child B"));
 const dl=el("dl");for(const line of preview.lines){dl.append(el("dt","",line.label),el("dd","",line.value));}out.append(dl);out.hidden=false;
 cardTimer=setTimeout(()=>clearCard(true),60000);
});
document.addEventListener("visibilitychange",()=>{if(document.hidden)clearCard(true);});
window.addEventListener("pagehide",()=>clearCard(true));
function renderInbox(){
 const panel=$("document-inbox");panel.hidden=state.view!=="more";const list=$("inbox-items");list.replaceChildren();if(panel.hidden)return;
 const rows=model.documentInbox(state.child,state.inboxReviews);
 for(const candidate of rows){
  const item=el("section","inbox-item");item.append(el("h3","",candidate.source),el("p","muted",(candidate.child==="a"?"Child A":"Child B")+" · "+candidate.state+" · Revision "+candidate.revision),el("p","",candidate.kind+" — "+candidate.title),el("p","muted","Suggested date: "+dateText(candidate.day)+(candidate.time?" · "+candidate.time:"")));
  if(candidate.state==="Pending"){
   const label=el("label","card-option"),confirm=el("input");confirm.type="checkbox";label.append(confirm,el("span","","I reviewed this fictional suggestion"));item.append(label);
   const actions=el("div","card-actions");
   for(const decision of ["accept","reject"]){
    const b=el("button",decision==="accept"?"action":"quiet",decision==="accept"?"Accept and create":"Reject");b.type="button";b.disabled=true;
    confirm.addEventListener("change",()=>{b.disabled=!confirm.checked;});
    b.addEventListener("click",()=>{const next=model.reviewDocument({id:candidate.id,child:state.child,expected:candidate.revision,decision,confirmed:confirm.checked},state.records,state.inboxReviews);if(!next){$("feedback").textContent="Review unavailable.";return;}state.records=next.records;state.inboxReviews=next.reviews;$("feedback").textContent=decision==="accept"?"Fictional record created.":"Fictional suggestion rejected.";render();$("inbox-heading").focus();});
    actions.append(b);
   }
   item.append(actions);
  }
  list.append(item);
 }
 if(!rows.length)list.append(el("p","muted","No fictional candidates in this view."));
 $("inbox-heading").tabIndex=-1;
}
function render(){
renderCalendar();renderBriefing();renderEmergency();renderInbox();
$("timeline-controls").hidden=state.view!=="children";
const records=state.view==="children"?model.timeline({child:state.child,query:state.query,kind:state.timelineKind,order:state.timelineOrder},state.records):model.select({...state,day:state.view==="calendar"?state.day:null,week:state.view==="calendar"?model.weekDays(state.weekStart):null},state.records);const [heading,kicker,title]=headings[state.view];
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
if(!extra.hidden)extra.append(el("h3","","Planned private modules"),el("p","muted","Health history, injury records, identity vault and real document storage are not available. The fictional document review inbox is above. The Life Timeline is in Children."));
renderDetail(records);
}
$("nav").addEventListener("click",e=>{const b=e.target.closest("button[data-view]");if(b){state.view=b.dataset.view;state.selected=null;state.day=null;render();}});
$("scope").addEventListener("click",e=>{const b=e.target.closest("button[data-child]");if(b){clearCard(true);state.child=b.dataset.child;state.selected=null;render();}});
$("search").addEventListener("input",e=>{state.query=e.target.value;state.selected=null;render();});
$("theme").addEventListener("click",()=>{state.dark=!state.dark;document.documentElement.dataset.gcTheme=state.dark?"dark":"light";$("theme").setAttribute("aria-pressed",String(state.dark));$("theme").textContent=state.dark?"Light mode":"Dark mode";});
function fillTitles(){const select=$("form-title");select.replaceChildren();for(const title of model.TITLES[$("form-kind").value]){const option=el("option","",title);option.value=title;select.append(option);}}
for(const kind of model.KINDS){const option=el("option","",kind);option.value=kind;$("form-kind").append(option);}
$("form-kind").addEventListener("change",fillTitles);
let returnFocus=null;
function openRecord(record=null){
returnFocus=document.activeElement;state.editing=record?.id??null;$("dialog-title").textContent=record?"Reschedule fictional record":"Add a practice record";
$("create-fields").hidden=Boolean(record);$("form-kind").value=state.view==="tasks"?"Task":state.view==="more"?"Note":"Appointment";fillTitles();
$("form-scope").value=state.child==="all"?"both":state.child;$("form-day").value=record?.day??state.day??state.weekStart;$("form-time").value=record?.time??"";$("form-error").textContent="";
$("record-dialog").showModal();(record?$("form-day"):$("form-kind")).focus();
}
$("add-record").addEventListener("click",()=>openRecord());
$("cancel-record").addEventListener("click",()=>$("record-dialog").close());
$("record-dialog").addEventListener("close",()=>{if(returnFocus?.isConnected)returnFocus.focus();else $("add-record").focus();});
$("record-form").addEventListener("submit",e=>{
e.preventDefault();const day=$("form-day").value,time=$("form-time").value;let record;
if(state.editing){
 const old=state.records.find(r=>r.id===state.editing);record=model.reviseRecord(old,day,time);
 if(record)state.records=state.records.map(r=>r.id===record.id?record:r);
}else{
 if(state.records.length>=64){$("form-error").textContent="Practice limit reached. Reload to reset.";return;}
 record=model.makeRecord({kind:$("form-kind").value,title:$("form-title").value,scope:$("form-scope").value,day,time},"demo-"+state.sequence);
 if(record){state.sequence++;state.records.push(record);}
}
if(!record){$("form-error").textContent="Choose a valid fictional record and date.";return;}
$("record-dialog").close();state.query="";$("search").value="";state.selected=record.id;
if(!record.children.includes(state.child)&&state.child!=="all")state.child="all";
if(state.view==="calendar"){if(!["Appointment","Event","Reminder"].includes(record.kind))state.view="home";else if(!model.weekDays(state.weekStart).includes(day))state.weekStart=day;state.day=null;}
if(state.view==="children"&&state.timelineKind!=="all"&&state.timelineKind!==record.kind){state.timelineKind="all";$("timeline-kind").value="all";}
if((state.view==="tasks"&&record.kind!=="Task")||(state.view==="more"&&record.kind!=="Note"))state.view="home";
$("feedback").textContent=state.editing?"Fictional record rescheduled.":"Practice record added.";render();
});
function moveWeek(offset){const next=model.shiftDay(state.weekStart,offset);if(next){state.weekStart=next;state.day=null;state.selected=null;render();}}
for(const kind of model.KINDS){const option=el("option","",kind);option.value=kind;$("timeline-kind").append(option);}
$("timeline-kind").addEventListener("change",e=>{state.timelineKind=e.target.value;state.selected=null;render();});
$("timeline-order").addEventListener("change",e=>{state.timelineOrder=e.target.value;state.selected=null;render();});
function moveBriefing(offset){const day=model.shiftDay(state.briefDay,offset);if(day){state.briefDay=day;render();}}
$("briefing-prev").addEventListener("click",()=>moveBriefing(-1));
$("briefing-next").addEventListener("click",()=>moveBriefing(1));
$("prev-week").addEventListener("click",()=>moveWeek(-7));$("next-week").addEventListener("click",()=>moveWeek(7));
$("all-week").addEventListener("click",()=>{state.day=null;state.selected=null;render();});
render();
