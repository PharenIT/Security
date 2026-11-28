const paths={
 agents:'<rect x="4" y="7" width="16" height="13" rx="4"/><path d="M12 3v4M2 12v3m20-3v3M8 12h1m6 0h1m-6 4h4"/>',
 skills:'<path d="m12 3 9 5-9 5-9-5zM3 12l9 5 9-5M3 16l9 5 9-5"/>',
 traffic:'<path d="M3 8h16m-4-4 4 4-4 4M21 16H5m4-4-4 4 4 4"/>',
 fold:'<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>',
 create:'<path d="M12 5v14M5 12h14"/>',
 overview:'<rect x="3" y="3" width="7" height="8" rx="2"/><rect x="14" y="3" width="7" height="5" rx="2"/><rect x="14" y="12" width="7" height="9" rx="2"/><rect x="3" y="15" width="7" height="6" rx="2"/>',
 issues:'<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v5M12 16h.01"/>',
 tools:'<path d="m9 6 8 6-8 6z"/><rect x="2.5" y="3" width="19" height="18" rx="4"/>',
 catalog:'<path d="M3 5c3-1 6-1 9 1 3-2 6-2 9-1v14c-3-1-6-1-9 1-3-2-6-2-9-1zM12 6v14"/>',
 reports:'<path d="M6 3h8l5 5v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v6h5M8 13h8m-8 4h6"/>',
 scans:'<rect x="3" y="5" width="18" height="16" rx="3"/><path d="M7 3v4m10-4v4M3 10h18M8 15h3"/>',
 settings:'<path d="M3 7h8m4 0h6M3 17h3m4 0h11"/><circle cx="13" cy="7" r="2.5"/><circle cx="8" cy="17" r="2.5"/>',
 folder:'<path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
 ok:'<circle cx="12" cy="12" r="8.5"/><path d="m8.3 12.3 2.5 2.5 4.9-5.3"/>',
 close:'<path d="m6.5 6.5 11 11m0-11-11 11"/>',
 manage:'<path d="M4.5 19.5 5.4 15.6 16 5a1.9 1.9 0 0 1 2.7 0l.3.3a1.9 1.9 0 0 1 0 2.7L8.4 18.6z"/><path d="m14.3 6.7 3 3"/>',
 copy:'<rect x="8.5" y="8.5" width="11" height="11" rx="2.2"/><path d="M15.5 8.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>',
 down:'<path d="m7 10 5 5 5-5"/>', tick:'<path d="m5 12 4 4L19 6"/>',
 search:'<circle cx="10.5" cy="10.5" r="6.5"/><path d="m16 16 4.5 4.5"/>',
 arrow:'<path d="M12 19V5m-6 6 6-6 6 6"/>',right:'<path d="m10 6 6 6-6 6"/>',
 filter:'<path d="M4 6h16M7 12h10m-7 6h4"/>',
 pentest:'<path d="M12 3 5 6v6c0 4.4 2.9 7.4 7 9 4.1-1.6 7-4.6 7-9V6zM9 12l2 2 4-4"/>',
};
export const icon=k=>'<svg aria-hidden="true" class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">'+paths[k]+'</svg>';
let active,sequence=0;
function dismiss(focus=false){
 if(!active)return;
 const {list,button,observer}=active;active=null;observer.disconnect();
 button.setAttribute("aria-expanded","false");button.removeAttribute("aria-controls");
 if(focus&&button.isConnected)button.focus();
 list.inert=true;list.setAttribute("aria-hidden","true");list.style.pointerEvents="none";
 if(matchMedia("(prefers-reduced-motion: reduce)").matches){list.remove();return}
 const exit=list.animate([{opacity:1},{opacity:0}],{duration:85});
 exit.onfinish=exit.oncancel=()=>list.remove();
}
function label(s){return s.getAttribute("aria-label")||s.closest("label")?.firstChild?.textContent?.trim()||"Auswahl"}
function open(s,b,fromEnd=false){
 if(active?.button===b){dismiss(true);return}dismiss();
 const list=document.createElement("div");list.className="choice-menu";list.id="choices-"+(++sequence);list.setAttribute("role","listbox");list.setAttribute("aria-label",label(s));
 for(const [i,opt] of Array.from(s.options).entries()){const el=document.createElement("div");el.className="choice-item";el.tabIndex=-1;el.setAttribute("role","option");el.setAttribute("aria-selected",String(opt.selected));el.textContent=opt.text;el.dataset.i=i;if(opt.selected)el.insertAdjacentHTML("beforeend",icon("tick"));list.append(el)}
 const parent=s.closest("dialog[open]")||document.body;parent.append(list);b.setAttribute("aria-controls",list.id);b.setAttribute("aria-expanded","true");
 function position(){
  const r=b.getBoundingClientRect();
  list.style.minWidth=Math.max(185,Math.min(360,r.width))+"px";
  const w=list.offsetWidth,h=list.offsetHeight;
  list.style.left=Math.max(8,Math.min(r.left,innerWidth-w-8))+"px";
  list.style.top=(r.bottom+h+12<=innerHeight?r.bottom+5:Math.max(8,r.top-h-5))+"px";
 }
 position();const observer=new ResizeObserver(position);observer.observe(document.querySelector("main"));observer.observe(b);
 active={list,button:b,position,observer};const items=[...list.children],focus=i=>items[(i+items.length)%items.length]?.focus({preventScroll:true});focus(fromEnd?items.length-1:Math.max(0,s.selectedIndex));
 function choose(el){s.selectedIndex=Number(el.dataset.i);dismiss(true);s.dispatchEvent(new Event("input",{bubbles:true}));s.dispatchEvent(new Event("change",{bubbles:true}));update(s,b)}
 list.addEventListener("click",e=>{const el=e.target.closest("[role=option]");if(el)choose(el)});
 let query="",last=0;list.addEventListener("keydown",e=>{const idx=items.indexOf(document.activeElement);
 if(e.key==="Escape"){e.preventDefault();e.stopPropagation();dismiss(true);return}
 if(e.key==="Tab"){dismiss(true);return}
 if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();focus(idx+(e.key==="ArrowDown"?1:-1));document.activeElement?.scrollIntoView({block:"nearest"});return}
 if(e.key==="Home"||e.key==="End"){e.preventDefault();focus(e.key==="Home"?0:items.length-1);return}
 if(e.key===" "||e.key==="Enter"){e.preventDefault();if(items[idx])choose(items[idx]);return}
 if(e.key.length===1){query=(Date.now()-last<650?query:"")+e.key.toLowerCase();last=Date.now();const match=items.findIndex(v=>v.textContent.toLowerCase().startsWith(query));if(match>=0)focus(match)}
 });
}
function update(s,b){const text=s.selectedOptions[0]?.text||"Projekt wählen";b.textContent="";if(s.id==="project")b.insertAdjacentHTML("afterbegin",icon("folder"));const value=document.createElement("span");value.textContent=text;b.append(value);b.insertAdjacentHTML("beforeend",icon("down"));b.setAttribute("aria-label",label(s)+": "+text);b.title=text;b.disabled=s.disabled||!s.options.length}
export function enhance(scope=document){for(const s of scope.querySelectorAll("select")){let b=s.nextElementSibling;
 if(!b?.classList.contains("choice")){b=document.createElement("button");b.type="button";b.className="choice";b.setAttribute("aria-haspopup","listbox");b.setAttribute("aria-expanded","false");s.hidden=true;s.after(b);
 b.addEventListener("click",e=>{e.preventDefault();e.stopPropagation();open(s,b)});b.addEventListener("keydown",e=>{if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();open(s,b,e.key==="ArrowUp")}})}
 update(s,b)}}
export function resetMenu(){dismiss()}
document.addEventListener("pointerdown",e=>{if(active&&!active.list.contains(e.target)&&!active.button.contains(e.target))dismiss()});
window.addEventListener("resize",()=>active?.position());document.addEventListener("scroll",e=>{if(active&&!active.list.contains(e.target))active.position()},{capture:true,passive:true});
