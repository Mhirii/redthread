// Changing the board: loose files, dropped and pasted evidence, new cards, links, and reconcile.
const Edit=(()=>{
const B=Big.api,$=s=>document.querySelector(s),{byId,all,links,ic,esc,port}=B,calm=matchMedia('(prefers-reduced-motion:reduce)').matches;
const cardAt=(x,y)=>{const e=document.elementsFromPoint(x,y).find(e=>e.closest&&e.closest('.c'));return e?byId[e.closest('.c').dataset.id]:null};
const nm=c=>(c.v?c.t:c.t||'Note'),short=(s,n=38)=>s.length>n?s.slice(0,n-1).trimEnd()+'…':s;
const put=(html,at)=>{const e=document.createElement('div');e.innerHTML=html;document.body.append(e.firstElementChild);return document.body.lastElementChild};
const undoAll=a=>()=>[...a].reverse().forEach(f=>f());
// change some fields, remember how to go back
const set=(c,p,who,log)=>{const o={};for(const k in p)o[k]=c[k];Object.assign(c,p);const h=log&&[who,log,'just now'];if(h)(c.hist=c.hist||[]).push(h);return()=>{Object.assign(c,o);if(h)c.hist.splice(c.hist.indexOf(h),1)}};
const drop=(a,x)=>{const i=a.indexOf(x);if(i>=0)a.splice(i,1)};

// ---- loose files
const shelf=$('#shelf'),tb=document.createElement('button');tb.className='b pop add';$('.tools').append(tb);
const ab=document.createElement('button');ab.className='b pop add';ab.textContent='+ Add card';$('.tools').append(ab);
let open=false;
function shelfDraw(){tb.hidden=!LOOSE.length||open;tb.textContent=LOOSE.length+(LOOSE.length>1?' loose files':' loose file');shelf.hidden=!open||!LOOSE.length;
  shelf.innerHTML=`<div class="top"><h2>${LOOSE.length} loose file${LOOSE.length>1?'s':''}</h2><button class="ic" data-x aria-label="Close">${ic('x',18)}</button></div><p class="sub" style="margin:0 0 var(--space-8)">Drag one onto a card, or press it and then the card.</p>`
  +LOOSE.map((f,i)=>`<button class="lf" data-l="${i}"><b>${ic(f.k==='log'||f.k==='code'?'doc':f.k==='curve'||f.k==='trace'?'runs':'evi')}${esc(f.t)}</b><span>${f.at?f.at+', '+f.from:'No time found'}</span></button>${f.guess&&byId[f.guess]?`<div class="lfg"><button class="lk" data-g="${i}">Maybe: ${esc(short(nm(byId[f.guess]),32))}</button></div>`:''}`).join('')+`<div style="padding:var(--space-8) 0 var(--space-6)"><button class="b" data-pick style="width:100%">Choose files, or paste a screenshot</button></div>`}
tb.onclick=()=>{open=true;shelfDraw()};
shelf.onclick=e=>{const b=e.target.closest('button');if(!b)return;const d=b.dataset;if(d.x!=null){open=false;shelfDraw()}else if(d.pick!=null)pick();else if(d.g){const f=LOOSE[+d.g],c=byId[f.guess];B.toCard(c,450);compose(f,c)}else if(d.l&&!dragged)aim(LOOSE[+d.l])};
let dragged=false;
shelf.addEventListener('pointerdown',e=>{const b=e.target.closest('.lf');if(!b)return;dragged=false;if(e.pointerType==='touch')return;const f=LOOSE[+b.dataset.l],x0=e.clientX,y0=e.clientY;
  const mv=e=>{if(!dragged&&Math.hypot(e.clientX-x0,e.clientY-y0)<6)return;if(!dragged){dragged=true;b.classList.add('up');carry(f,e)}};
  const up=()=>{removeEventListener('pointermove',mv);removeEventListener('pointerup',up);b.classList.remove('up');setTimeout(()=>dragged=false,30)};addEventListener('pointermove',mv);addEventListener('pointerup',up)});
// a file in the hand: it swings a little behind the mouse
const takes=c=>c.h==='hyp'||c.h==='rc'||c.h==='sym'||c.h==='que';
function carry(f,e){const g=put(`<div id="ghost">${B.plate(f,0)}</div>`);let x=e.clientX,y=e.clientY,r=0,v=0,lx=x,on=null,live=true;
  B.world.classList.add('linking');all.forEach(c=>c.el.classList.toggle('can',takes(c)));
  (function step(){if(!live)return;v+=((x-lx)*.9-r)*.12;v*=.82;r+=v;lx=x;g.style.transform=`translate(${x-105}px,${y+8}px) rotate(${calm?0:Math.max(-16,Math.min(16,r))}deg)`;edge(x,y);requestAnimationFrame(step)})();
  const mv=e=>{x=e.clientX;y=e.clientY;const c=cardAt(x,y),q=c&&takes(c)?c:null;if(q!==on){on&&on.el.classList.remove('on');on=q;on&&on.el.classList.add('on')}};
  const up=()=>{live=false;removeEventListener('pointermove',mv);removeEventListener('pointerup',up);if(on&&!calm)g.animate([{},{transform:g.style.transform+' scale(.5)',opacity:0}],{duration:160});setTimeout(()=>g.remove(),on&&!calm?150:0);calmDown();const r=port.getBoundingClientRect();if(on)compose(f,on);else if(x>r.left&&x<r.right&&y>r.top&&y<r.bottom&&!document.elementFromPoint(x,y).closest('#shelf'))compose(f,null)};
  addEventListener('pointermove',mv);addEventListener('pointerup',up)}
function edge(x,y){const r=port.getBoundingClientRect(),m=46,s=9;let dx=0,dy=0;if(x>r.left&&x<r.right&&y>r.top&&y<r.bottom){if(x<r.left+m&&!open)dx=s;if(x>r.right-m)dx=-s;if(y<r.top+m)dy=s;if(y>r.bottom-m)dy=-s}if(dx||dy){const c=B.cam;B.fly({x:c.x+dx,y:c.y+dy,z:c.z},0)}}
function calmDown(){B.world.classList.remove('linking');all.forEach(c=>c.el.classList.remove('can','on','src'))}

// ---- point at a card (touch, keyboard, or when dragging is awkward)
let aiming=null;
function banner(t){unbanner();const b=put(`<div id="say1" class="pop"><span>${t}</span><button class="b">Cancel</button></div>`);b.querySelector('button').onclick=cancelAim}
const unbanner=()=>$('#say1')?.remove();
function cancelAim(){aiming=null;unbanner();calmDown()}
function aimAt(ok,text,fn){Fan.close(true);aiming={ok,fn};B.world.classList.add('linking');all.forEach(c=>c.el.classList.toggle('can',ok(c)));banner(text)}
const aim=f=>{open=false;shelfDraw();if(B.level==='far'&&f.guess)B.toCard(byId[f.guess],450);aimAt(takes,`Press the card that <b>${esc(f.t)}</b> belongs to`,c=>compose(f,c))};
port.addEventListener('click',e=>{if(justLinked||e.target.closest('.hnd')){e.stopImmediatePropagation();e.preventDefault();return}
  if(!aiming)return;const c=e.target.closest('.c');if(!c)return;e.stopImmediatePropagation();const q=byId[c.dataset.id];if(!aiming.ok(q)){B.toast(aiming.no?aiming.no(q):'That card can\'t hold files');return}const fn=aiming.fn;cancelAim();fn(q)},true);

// ---- links: drag from the dot on a card's edge
let justLinked=false;
const E=(a,b,k)=>k==='causes'?[a.id,b.id,'chain',k]:k==='fixes'?[a.id,b.id,'chain',k]:[a.id,b.id,'',k];
function ways(a,b){ // what may be connected, and the sentence for it
  const o=[],ex=(cause,eff)=>o.push({l:E(eff,cause,'causes'),t:[cause,'explains',eff]}),is=(c,...h)=>h.includes(c.h);if(a===b||a.s==='out'||b.s==='out')return o;
  if(is(a,'hyp','rc')&&is(b,'sym'))ex(a,b);else if(is(b,'hyp','rc')&&is(a,'sym'))ex(b,a);
  else if(a.h==='rc'&&b.h==='hyp')ex(a,b);else if(b.h==='rc'&&a.h==='hyp')ex(b,a);else if(a.h==='hyp'&&b.h==='hyp'){ex(a,b);ex(b,a)}
  else if(a.h==='sym'&&b.h==='sym')o.push({l:E(a,b,'same'),t:[a,'is the same problem as',b]});
  else{const[r,x]=a.h==='rec'?[a,b]:[b,a];if(r.h==='rec'&&x.h==='rc')o.push({l:E(r,x,'fixes'),t:[r,'fixes',x]});const[g,y]=a.h==='chg'?[a,b]:[b,a];if(g.h==='chg'&&is(y,'sym','hyp'))o.push({l:E(g,y,'affects'),t:[g,'may have caused',y]})}
  return o}
const loops=(from,to)=>{const seen=new Set(),go=i=>i===from||!seen.has(i)&&(seen.add(i),links.some(l=>l[2]==='chain'&&l[3]!=='fixes'&&l[0]===i&&go(l[1])));return go(to)};
const joined=(a,b)=>links.some(l=>l[0]===a.id&&l[1]===b.id||l[1]===a.id&&l[0]===b.id);
const why=(a,b)=>a.s==='out'||b.s==='out'?'One of them is ruled out. Reopen it first.':b.h==='note'||a.h==='note'?'Notes stay loose. They aren\'t part of the argument.':a.h==='rec'||b.h==='rec'?'A recommendation can only fix a root cause.':a.h==='que'||b.h==='que'?'Answer a question with a file or a sentence, not with a link.':a.h==='chg'||b.h==='chg'?'A change can only be linked to a symptom or a hypothesis.':'These two can\'t be connected.';
function join(a,b,x,y){if(joined(a,b)){B.toast('Already connected');B.mark(a.id);return}
  const w=ways(a,b).filter(o=>o.l[2]!=='chain'||o.l[3]==='fixes'||!loops(o.l[0],o.l[1]));if(!w.length){B.toast(ways(a,b).length?'That would go in a circle: each would explain the other.':why(a,b));return}
  const make=o=>{links.push(o.l);const log=`You connected it: ${nm(o.t[0])} ${o.t[1]} ${nm(o.t[2])}`,u=[a,b].map(c=>set(c,{},'man',log));B.heads();B.mark(o.t[0].id);
    const r=o.l[3]==='causes'&&o.t[0].s==='conf'&&(o.t[2].h==='sym'||o.t[2].s==='conf');B.toast(`${short(nm(o.t[0]),30)} ${o.t[1]} ${short(nm(o.t[2]),30)}${r?'. Both are confirmed, so it is a red thread.':''}`,()=>{drop(links,o.l);undoAll(u)();B.heads();B.mark(a.id)})};
  if(w.length===1)return make(w[0]);
  const m=$('#menu');m.innerHTML='<p>Which way round?</p>'+w.map((o,i)=>`<button data-i="${i}"><b>${esc(short(nm(o.t[0])))}</b> ${o.t[1]} <b>${esc(short(nm(o.t[2])))}</b></button>`).join('');m.hidden=false;
  m.style.left=Math.max(8,Math.min(innerWidth-310,x-150))+'px';m.style.top=Math.max(8,Math.min(innerHeight-m.offsetHeight-8,y+14))+'px';m.querySelector('button').focus();m.onclick=e=>{const q=e.target.closest('button');if(q){m.hidden=true;make(w[+q.dataset.i])}}}
addEventListener('pointerdown',e=>{if(!$('#menu').hidden&&!e.target.closest('#menu'))$('#menu').hidden=true},true);
port.addEventListener('pointerdown',e=>{const h=e.target.closest('.hnd');if(!h)return;e.stopImmediatePropagation();e.preventDefault();Fan.close(true);justLinked=true;
  const a=byId[h.closest('.c').dataset.id],rope=$('#rope');let x=e.clientX,y=e.clientY,on=null,live=true,mx=x,my=y,vx=0,vy=0;
  B.world.classList.add('linking');a.el.classList.add('src');all.forEach(c=>c.el.classList.toggle('can',c!==a&&ways(a,c).length>0&&!joined(a,c)));
  (function step(){if(!live)return;const s=B.screen(a);let ex=x,ey=y,x0=s.x+s.w,y0=s.y+s.h/2;if(on){const t=B.screen(on);ex=t.x+t.w/2<x0?t.x+t.w:t.x;ey=t.y+t.h/2}
    const len=Math.hypot(ex-x0,ey-y0),tx=(x0+ex)/2,ty=(y0+ey)/2+Math.max(12,90-len*.12); // the middle hangs, and lags behind
    vx=(vx+(tx-mx)*.09)*.8;vy=(vy+(ty-my)*.09)*.8;if(calm){mx=tx;my=ty}else{mx+=vx;my+=vy}
    rope.innerHTML=`<path d="M${x0} ${y0}Q${mx} ${my} ${ex} ${ey}" stroke="var(--thread-shadow)" stroke-opacity=".3" stroke-width="4" transform="translate(0 5)"/><path d="M${x0} ${y0}Q${mx} ${my} ${ex} ${ey}" stroke="var(--on-board)" stroke-width="3"/><circle cx="${x0}" cy="${y0}" r="6" fill="var(--focus)"/><circle cx="${ex}" cy="${ey}" r="6" fill="var(--focus)"/>`;edge(x,y);requestAnimationFrame(step)})();
  const mv=e=>{x=e.clientX;y=e.clientY;const c=cardAt(x,y),q=c&&c.el.classList.contains('can')?c:null;if(q!==on){on&&on.el.classList.remove('on');on=q;on&&on.el.classList.add('on')}};
  const up=()=>{live=false;rope.innerHTML='';removeEventListener('pointermove',mv);removeEventListener('pointerup',up);const c=on||cardAt(x,y);calmDown();if(c&&c!==a)join(a,c,x,y);setTimeout(()=>justLinked=false,60)};addEventListener('pointermove',mv);addEventListener('pointerup',up)},true);
function connect(a){B.closeCard();B.toCard(a,300);aimAt(c=>c!==a&&ways(a,c).length>0&&!joined(a,c),`Press the card to connect with <b>${esc(short(nm(a)))}</b>`,c=>{const s=B.screen(c);join(a,c,s.x+s.w/2,s.y+s.h/2)});aiming.no=c=>c===a?'That is the same card':joined(a,c)?'Already connected':why(a,c);a.el.classList.add('src')}

// ---- files from outside: drop, paste or pick. Pictures are shown for real, nothing leaves the browser.
let target=null;const inp=$('#file');
function pick(c){target=c||null;inp.value='';inp.click()}
inp.onchange=()=>take([...inp.files],target);
const stamp=n=>{const m=/(\d{4})[-_.](\d\d)[-_.](\d\d)\D+?(\d{1,2})[.:_h-](\d\d)/.exec(n);return m?m[4].padStart(2,'0')+':'+m[5]:''};
const kb=n=>n>1048576?(n/1048576).toFixed(1)+' MB':Math.max(1,Math.round(n/1024))+' KB';
async function take(fs,c){if(!fs.length)return;const file=fs[0],n=file.name||'Pasted screenshot';
  if(/\.(jtl|jmx)$/i.test(n)){B.toast('Test results belong in a run of their own');goScene(7);return}
  const at=stamp(n),x={t:n,s:'',c:'',at,from:at?'from the file name':'',size:kb(file.size),own:1,o:{}};
  if(/^image\//.test(file.type)){x.k='img';x.o.src=URL.createObjectURL(file)}
  else if(/\.(log|txt|csv|json|ya?ml|md|out)$/i.test(n)){x.k='code';x.o.l=(await file.slice(0,4000).text()).split(/\r?\n/).filter(l=>l.trim()).slice(0,5).map(l=>[' ',l.slice(0,38),0])}
  else{B.toast(`${short(n,30)} can't be read. A screenshot of it works.`);return}
  fs.slice(1).forEach(()=>0);if(fs.length>1)B.toast('One at a time here. The rest would wait with the loose files.');compose(x,c)}
const board=()=>!$('#full').hidden;
port.addEventListener('dragover',e=>{e.preventDefault();port.classList.add('droph');B.world.classList.add('linking');const c=cardAt(e.clientX,e.clientY);all.forEach(q=>{q.el.classList.toggle('can',takes(q));q.el.classList.toggle('on',q===c&&takes(q))})});
const dl=()=>{port.classList.remove('droph');calmDown()};port.addEventListener('dragleave',e=>{if(!port.contains(e.relatedTarget))dl()});
port.addEventListener('drop',e=>{e.preventDefault();const c=cardAt(e.clientX,e.clientY);dl();take([...e.dataTransfer.files],c&&takes(c)?c:null)});
addEventListener('dragover',e=>e.preventDefault());addEventListener('drop',e=>e.preventDefault());
addEventListener('paste',e=>{if(!board()||!$('#cmp').hidden||e.target.matches&&e.target.matches('input,textarea,[contenteditable]'))return;const f=[...e.clipboardData.files];if(f.length){const c=B.cur&&byId[B.cur];take(f,c&&takes(c)?c:null)}});

// ---- the form: what does this file show?
const cmp=$('#cmp');let veil;
function sheet(h){veil=put('<div class="veil2"></div>');veil.onclick=shutForm;cmp.innerHTML=h;cmp.hidden=false}
function shutForm(){cmp.onkeydown=null;cmp.hidden=true;cmp.innerHTML='';veil&&veil.remove();veil=null}
cmp.addEventListener('keydown',e=>{if(e.key==='Escape')shutForm();if(e.key==='Enter'&&(e.metaKey||e.ctrlKey))cmp.querySelector('.b.m')?.click();e.stopPropagation()});
// Nothing here is required. Whatever stays empty, the AI fills in after "Add it".
function compose(f,c,old){const sample=!f.own;let side=old?f.s:'ai',mark=f.mark||'',pts=[];const where=()=>byId[$('#cw')?.value];
  const opts=CASES.map(g=>{const cs=g.c.filter(takes);return cs.length?`<optgroup label="${esc(g.n)}">${cs.map(q=>`<option value="${q.id}" ${c&&q.id===c.id?'selected':''}>${esc((q.v?q.v+' ':'')+nm(q))}</option>`).join('')}</optgroup>`:''}).join('');
  sheet(`<h2>${old?'Change what it says':'Add '+esc(short(f.t,34))}</h2><p class="sub" style="margin:var(--space-4) 0 0;font-size:var(--text-base)">${old?'':B.connected?'In a hurry? Just add it. The AI fills in whatever you leave open.':'No AI is connected. Whatever you leave open gets filled in once one is.'}</p><div class="g"><div><div id="mk"></div><div class="row" style="margin-top:var(--space-8);justify-content:space-between"><span class="sub">Draw on it to point something out</span><button class="b" id="ce" hidden style="min-height:var(--control-s)">Erase</button></div></div>
  <div><div class="f"><label for="cw">Goes on</label><select id="cw" ${old?'disabled':''}><option value="">Let the AI find the card</option>${opts}</select></div><div class="f" id="cs"></div>
  <div class="f"><label for="cc" id="cl">What it shows</label><textarea id="cc" rows="3" placeholder="${old?'':'Leave empty and the AI writes it'}">${esc(old?f.c:f.own?f.c:'')}</textarea></div>
  <div class="f"><label for="ct">Time${f.at&&f.from?`<span class="guess">${esc(f.from)}</span>`:''}</label><input id="ct" value="${f.at||''}" placeholder="Leave empty if you don't know"></div></div></div>
  <div class="row" style="justify-content:flex-end;margin-top:var(--space-6)"><button class="b" id="cx">Cancel</button><button class="b m" id="cy" style="min-height:var(--control-l);padding:0 var(--space-24)">${old?'Save':'Add it'} <kbd>Enter</kbd></button></div>`);
  const mk=$('#mk'),pic=()=>{mk.innerHTML=B.plate({...f,s:'',ai:0,mark},0);$('#ce').hidden=!mark};pic();
  const sides=()=>{const q=where(),qq=q&&q.h==='que';$('#cl').textContent=qq?'The answer':'What it shows';$('#cs').hidden=qq;$('#cs').innerHTML=`<label>It speaks</label><div class="opt">${[...(old?[]:[['ai','AI decides','bot']]),['for','for it','check'],['against','against it','x'],['','neither','note']].map(o=>`<button data-s="${o[0]}" aria-pressed="${side===o[0]}">${ic(o[2],14)}${o[1]}</button>`).join('')}</div>`};sides();
  $('#cw').onchange=sides;$('#cs').onclick=e=>{const b=e.target.closest('button');if(b){side=b.dataset.s;sides()}};$('#ce').onclick=()=>{mark='';pic()};$('#cx').onclick=shutForm;
  // a red pen, in the picture's own coordinates
  mk.onpointerdown=e=>{mk.setPointerCapture(e.pointerId);const at=e=>{const r=mk.querySelector('.pf>svg').getBoundingClientRect();return[(e.clientX-r.left)/r.width*288,(e.clientY-r.top)/r.height*152]};pts=[at(e)];const base=mark;
    mk.onpointermove=e=>{const p=at(e),q=pts[pts.length-1];if(Math.hypot(p[0]-q[0],p[1]-q[1])<2.5)return;pts.push(p);mark=(base?base:'')+'M'+pts.map(p=>p.map(n=>n.toFixed(1)).join(' ')).join('L');pic()};mk.onpointerup=()=>mk.onpointermove=null};
  $('#cy').onclick=()=>{const q=where(),txt=$('#cc').value.trim(),at=$('#ct').value.trim();shutForm();
    if(old){const u=set(f,{s:side,c:txt||f.c,at,mark,ai:0,better:null},'man');const done=()=>{B.redraw(q);B.unpanel()};done();B.toast('Saved',()=>{u();done()});return}
    if(!q)return seek(f,{side,txt,at,mark});attach(q,{k:f.k,t:f.t,o:f.o,s:q.h==='que'?'':side,c:txt,mark,at,own:f.own},f)};
  cmp.onkeydown=e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.target.matches('textarea,select,button')){e.preventDefault();$('#cy').click()}};
  setTimeout(()=>$('#cy')?.focus(),30)}
// no card chosen: the AI looks for one
function seek(f,g){if(!B.connected||!f.guess||!byId[f.guess]){if(!LOOSE.includes(f)){LOOSE.push({...f,s:'',at:g.at,from:''});}open=true;shelfDraw();B.toast(!B.connected?'It waits with the loose files until an AI connects.':f.own?'It waits with the loose files. This mock-up\'s AI can\'t read your own files.':'No card fits yet, so it stays with the loose files.');return}
  const q=byId[f.guess];B.toCard(q,500);attach(q,{k:f.k,t:f.t,o:f.o,s:g.side,c:g.txt,mark:g.mark,at:g.at,found:1},f)}
function attach(q,g,src){const i=LOOSE.indexOf(src),que=q.h==='que',need=!g.c||g.s==='ai';
  const u=[set(q,{files:[...(q.files||[]),g],...(que&&g.c?{ans:g.c}:{})},'man',que&&g.c?`You answered it with ${g.t}`:`You added ${g.t}`)];
  if(i>=0){LOOSE.splice(i,1);u.push(()=>LOOSE.splice(i,0,src))}news++;u.push(()=>news--);let gone=false;
  const done=()=>{B.redraw(q);B.relay(q.id);shelfDraw();rcb();B.unpanel()},undo=()=>{gone=true;undoAll(u)();done()};
  if(need&&g.s===''&&!que)g.s0='';if(need&&que)g.s='ai';
  B.redraw(q,true);done();if(B.level!=='near')B.toCard(q,450);
  B.toast(need?(g.found?`Put on ${short(nm(q),30)}. The AI is reading it.`:B.connected?'Added. The AI does the rest.':'Added. The AI reads it once one is connected.'):que?'Answered':'Added to '+short(nm(q),34),undo);
  if(!need){clash(q,g,u);return}
  B.task(q.id,'Read '+g.t,['Looking at '+g.t,'Finding the time','Comparing with this card'],'Read '+g.t,()=>{if(gone||!q.files.includes(g))return;read(q,g,src,que);clash(q,g,u);done();},1)}
// what the AI makes of it. It only fills gaps, and everything it fills is marked.
function read(q,g,src,que){const right=!src.guess||src.guess===q.id,mine=src.own;
  if(!g.c)g.c=mine?'In the real app, the AI describes your picture here.':src.c;if(!g.at&&src.at)g.at=src.at;g.ai=1;
  if(que){g.s='';if(!q.ans&&!mine){q.sugAns=right?'Eight. The test had six.':'';q.tag=right?['Answer?','evi']:null}}
  else if(g.s==='ai')g.s=mine||!right?'':src.s||'for';
  if(!right&&!mine)g.better=src.guess;
  (q.hist=q.hist||[]).push(['bot',`The AI read ${g.t}`,'just now']);
  if(g.better)B.toast(`${short(g.t,24)} looks more like "${short(nm(byId[g.better]),30)}"`,null,['Move it',()=>better(q,q.files.indexOf(g))]);
  else if(que&&q.sugAns)B.toast('The AI found the answer in it',null,['Look',()=>B.openCard(q.id)])}
function clash(q,g,u){if(g.s==='against'&&q.s==='conf'){u.push(set(q,{tag:['Check again','sym']}));B.redraw(q);B.toast('This speaks against something confirmed. Check it again.',null,['Look',()=>B.openCard(q.id,'case',q.files.indexOf(g))])}}
function right(c,i){const f=c.files[i];f.ai=0;f.better=null;(c.hist=c.hist||[]).push(['man',`You checked ${f.t}`,'just now']);B.redraw(c);B.unpanel()}
const fix=(c,i)=>compose(c.files[i],c,true);
function better(c,i){const f=c.files[i],t=byId[f&&f.better];if(!t)return;const src=[...LOOSE,f].find(x=>x.t===f.t),u=[set(c,{files:c.files.filter(x=>x!==f)},'man',`You moved ${f.t} to "${nm(t)}"`),set(t,{files:[...(t.files||[]),f]},'man',`${f.t} came from "${nm(c)}"`),set(f,{better:null,s:t.h==='que'?'':'for'})];if(t.h==='que'&&!t.ans)u.push(set(t,{sugAns:'Eight. The test had six.',tag:['Answer?','evi']}));
  const d=()=>{B.redraw(c);B.redraw(t);B.relay()};d();B.openCard(t.id,'case',t.files.indexOf(f));B.toast('Moved',()=>{undoAll(u)();d();B.unpanel()})}

// ---- a new card
const KIND=[['hyp','Hypothesis','What might explain it?'],['sym','Symptom','What did you see?'],['rec','Recommendation','What should be done?'],['chg','Change','What is different?'],['que','Open question','What do you need to know?'],['note','Note','Anything']];
let nid=0;
function newCard(gi){let h='hyp';sheet(`<h2>New card</h2><div class="f" style="margin-top:var(--space-12)"><div class="opt" id="nk"></div></div><div class="f"><label for="nt1" id="nl"></label><input id="nt1"></div><div class="f"><label for="nb">More, if it helps</label><textarea id="nb" rows="2"></textarea></div><div class="f"><label for="ng">Part of</label><select id="ng">${CASES.map((g,i)=>`<option value="${i}" ${i===gi?'selected':''}>${esc(g.n)}</option>`).join('')}<option value="new">Something new</option></select></div><div class="row" style="justify-content:flex-end"><span class="warn" id="cq" style="margin:0 auto 0 0"></span><button class="b" id="cx">Cancel</button><button class="b m" id="cy">Add card</button></div>`);
  const k=()=>{$('#nk').innerHTML=KIND.map(q=>`<button data-h="${q[0]}" aria-pressed="${q[0]===h}">${ic(q[0],15)}${q[1]}</button>`).join('');$('#nl').textContent=KIND.find(q=>q[0]===h)[2]};k();$('#nk').onclick=e=>{const b=e.target.closest('button');if(b){h=b.dataset.h;k();$('#nt1').focus()}};$('#cx').onclick=shutForm;
  const save=()=>{const t=$('#nt1').value.trim(),b=$('#nb').value.trim(),g=$('#ng').value;if(!t){$('#cq').textContent='It needs a title.';$('#nt1').focus();return}shutForm();const isN=h==='note';let G;
    if(g==='new'){G={n:t,c:[]};CASES.push(G)}else G=CASES[+g];const c={id:'u'+(++nid),h,t:isN?'':t,b:isN?t+(b?' '+b:''):b,g:CASES.indexOf(G),by:'man',s:h==='hyp'||h==='rec'?'open':'',w:h==='sym'||h==='chg'?'Added by you':'',vis:h==='note'?'Private':'Internal',hist:[['man','You added this','just now']]};
    G.c.push(c);if(g==='new')B.groups();B.add(c);B.redraw(c,true);B.relay();B.toCard(c,480);B.mark(c.id);B.toast('Added',()=>{drop(G.c,c);if(g==='new')drop(CASES,G);remove(c);if(g==='new')B.groups();B.mark(null);B.relay()})};
  $('#cy').onclick=save;$('#nt1').onkeydown=e=>{if(e.key==='Enter')save()};setTimeout(()=>$('#nt1')?.focus(),30)}
function remove(c){const h=CASES.find(g=>g.c.includes(c));if(h)h.loose=1;setTimeout(B.tidyB,0);c.el.remove();drop(all,c);delete byId[c.id];for(let i=links.length;i--;)if(links[i].includes(c.id))links.splice(i,1)}
const midCase=(x,y)=>{const r=port.getBoundingClientRect(),c=B.cam;x=((x??r.left+r.width/2)-r.left-c.x)/c.z;y=((y??r.top+r.height/2)-r.top-c.y)/c.z;let b=0,d=1e9;CASES.forEach((g,i)=>{const q=Math.hypot(Math.max(g.x-x,0,x-g.x-g.w),Math.max(g.y-y,0,y-g.y-g.hh));if(q<d){d=q;b=i}});return b};
ab.onclick=()=>newCard(midCase());
port.addEventListener('dblclick',e=>{if(!e.target.closest('.c,.tools,.pop'))newCard(midCase(e.clientX,e.clientY))});
addEventListener('keydown',e=>{if(!board()||!cmp.hidden||e.target.matches('input,textarea,select,[contenteditable]')||e.ctrlKey||e.metaKey||e.altKey)return;const k=e.key.toLowerCase();if(k==='escape'&&aiming)cancelAim();else if(k==='n'){e.preventDefault();newCard(midCase())}else if(state==='review'&&!$('#dif').hidden&&(k==='a'||k==='d')){e.preventDefault();judge(sel,k==='a')}});

// ---- reconcile
const dif=$('#dif'),RUNF=['stress-2.jtl','stress-2-b.jtl','checkout.jmx','jmeter.log','jmeter-server-3.log','pool-metrics.csv','Screenshot 2026-09-21 at 16.42.png','jmeter-server-1.log'];
let state='new',news=0,props=[],facts=[],sel=0,back=[],timer;
function rcb(){const b=$('#rcb'),n=(state==='new'?RUNF.length:0)+news;b.innerHTML=state==='run'?'<span class="dotp"></span>Reconciling':state==='review'?(props.some(p=>p.s==null)?`<span class="n">${props.filter(p=>p.s==null).length}</span> to decide`:'All decided'):n?`Reconcile <span class="n">${n}</span>`:'Up to date'}
$('#rcb').onclick=()=>{if(state==='done'&&!news){B.toast('Nothing new since the last time');return}show()};
function show(){B.closeCard();$('#ai').hidden=true;open=false;shelfDraw();dif.hidden=false;pane()}
const M7={a1:1.2,a2:1,a3:598,b1:3.3,b2:1.6,c1:100,f1:.4,f2:1.1,e1:12,e2:2,e3:1.2,d1:1.4,i1:6,g1:2.3,h1:910};
const head=(t,s)=>`<div class="ph" style="padding-bottom:var(--space-12)"><div class="l" style="justify-content:space-between"><h2 style="margin:0">${t}</h2><button class="ic" data-d="x" aria-label="Close">${ic('x',18)}</button></div><p style="margin:var(--space-2) 0 0">${s}</p></div>`;
const STEP=()=>['Reading 8 files','Looking for problems in Stress 2','Comparing with the other 6 runs',B.connected?`Checking ${all.length} cards against the new data`:'Waiting for an AI to look at the cards'];
let at=0,pc=0;
function pane(){const y=dif.querySelector('.pb')?.scrollTop||0;
  if(state==='new'||state==='done')dif.innerHTML=state==='new'?head('8 new files',`From Stress 2, the repeat after the fixes${news?`. Plus ${news} you added by hand`:''}.`)+`<div class="pb"><p style="margin:0 0 var(--space-16);font-size:var(--text-base);line-height:var(--lead-base)">Reconcile reads everything again, old and new, and lists what should change. New measurements go straight in. Anything that changes a conclusion waits for you.</p><button class="b m" data-d="go" style="width:100%;min-height:var(--control-l)">Reconcile</button><div style="margin-top:var(--space-20)">${RUNF.map(f=>`<div class="ln" style="cursor:default">${ic(/png/.test(f)?'evi':'doc')}<span>${f}</span></div>`).join('')}</div></div>`
    :head('Board is up to date',summary())+`<div class="pb">${factList()}<div style="margin-top:var(--space-24)" class="row"><button class="b m" data-d="fit">See the whole board</button><button class="b" data-d="undo">Take it all back</button></div></div>`;
  if(state==='run'){dif.innerHTML=head('Reconciling','You can keep working while it runs.')+`<div class="pb"><div class="barx"><i id="rb" style="width:${pc}%"></i></div><ol class="st3">${STEP().map((s,i)=>`<li class="${i<at?'ok':i===at?'now':''}">${i<at?ic('check',16):i===at?ic('eye',16):'<span style="width:16px"></span>'}<span>${s}</span></li>`).join('')}</ol><button class="b" data-d="skip">Skip the wait</button></div>`}
  if(state==='review'){const left=props.filter(p=>p.s==null).length;dif.innerHTML=head('What changed',left?`${left} need${left===1?'s':''} your decision.`:'Everything is decided.')+`<div class="pb"><section><h3>Added for you</h3>${factList()}</section><section><h3>Your call</h3>${props.map((p,i)=>`<div class="pr ${i===sel?'on':''} ${p.s===0?'no':''}" style="--pk:${tok(p.k)}"><button data-p="${i}" aria-expanded="${i===sel}"><span class="kd">${p.kd}</span><b>${esc(p.t)}</b><span class="ds">${p.s==null?'':p.s?`<span class="st k-fix">${ic('check',13)}Accepted</span>`:'Denied'}</span></button>${i===sel?`<p>${esc(p.why)}</p><div class="ba"><div>${p.a}</div>${ART.arrow}<div>${p.b}</div></div><div class="row">${p.s==null?`<button class="b m" data-ok="${i}">Accept <kbd>A</kbd></button><button class="b" data-no="${i}">Deny <kbd>D</kbd></button>`:`<button class="b" data-un="${i}">Undo</button>`}<button class="b" data-op="${p.id}">Open card</button></div>`:''}</div>`).join('')}</section>
    ${left>1?`<button class="b" data-d="rest" style="width:100%;min-height:var(--control-l)">Accept the ${left} left</button>`:left?'':`<button class="b m" data-d="done" style="width:100%;min-height:var(--control-l)">Finish</button>`}</div>`}
  const pb=dif.querySelector('.pb');if(pb)pb.scrollTop=y}
const summary=()=>{const a=props.filter(p=>p.s).length,d=props.filter(p=>p.s===0).length;return`${a} accepted, ${d} denied. Your decisions are in each card's history.`};
const factList=()=>facts.map(f=>`<button class="fc" data-f="${f.id}">${`<span class="${f.c}">${ic(f.i,15)}</span>`}<span>${f.t}</span><em class="${f.c}">${f.v||''}</em></button>`).join('');
function begin(){state='run';at=0;pc=0;pane();rcb();B.fit(600);const gs=[...document.querySelectorAll('.grp')];let n=0;const T=calm?1:46;clearInterval(timer);timer=setInterval(()=>{n++;pc=Math.min(100,n/T*100);const a=Math.min(3,Math.floor(n/T*4));gs.forEach((g,i)=>g.classList.toggle('scan',a===3&&Math.floor((n/T*4-3)*gs.length)===i));if(a!==at){at=a;pane()}else{const b=$('#rb');if(b)b.style.width=pc+'%'}if(n>=T)finishRun()},110)}
function finishRun(){clearInterval(timer);document.querySelectorAll('.scan').forEach(g=>g.classList.remove('scan'));const u=[];
  RUNS.push(['Stress 2','1,500 users']);u.push(()=>RUNS.pop());B.runsBar();
  for(const i in M7){const c=byId[i];if(!c)continue;const good={a1:'1.2 s in Stress 2',a2:'1.0 s in Stress 2',a3:'598/s in Stress 2',d1:'1.4 GB in Stress 2',i1:'6 s in Stress 2'}[i],still=['b1','b2','c1','g1','h1'].includes(i);u.push(set(c,{m:[...c.m,M7[i]],...(good?{fixed:good,tag:['Gone','fix']}:{}),...(still?{r:[...c.r,6]}:{}),...(i==='c1'?{tag:['Again','sym']}:{})},'bot',good?'Gone in Stress 2':still?'Seen again in Stress 2':'Measured in Stress 2'))}
  const G={n:'Refunds are slow',c:[]};const n1={id:'n1',h:'sym',t:'Refund p90',b:'Refunds are new in the test script, so nobody saw this before.',r:[6],w:'Stress 2, 14:35',v:'2.9 s',o:'0.9 s over the SLA',m:[0,0,0,0,0,0,2.9],lim:2,u:' s',by:'bot',s:'',tag:['New','new']};
  const n2={id:'n2',h:'hyp',t:'Refunds scan the whole table too',b:'The query filters on refunds.order_id, and no migration ever added an index for it.',r:[6],s:'sug',by:'bot',why:'The same pattern as the checkout problem: one query takes nearly all the time, and it reads every row.'};
  const add=cs=>{G.c=cs;CASES.push(G);B.groups();cs.forEach(c=>{c.g=CASES.length-1;B.add(c)})};add(B.connected?[n1,n2]:[n1]);if(B.connected)links.push(['n1','n2','']);u.push(()=>{G.c.slice().forEach(remove);drop(CASES,G);B.groups()});
  facts=[{id:'',i:'runs',c:'k-evi',t:'Stress 2 is on the board',v:'7th run'},{id:'a1',i:'check',c:'k-fix',t:'5 symptoms are gone',v:'4.2 to 1.2 s'},{id:'c1',i:'warn',c:'k-sym',t:'Login failed again',v:'14:41'},{id:'n1',i:'sym',c:'k-sym',t:'New: refunds are slow',v:'2.9 s'}];
  back=[undoAll(u)];props=B.connected?makeProps():[];sel=0;state='review';all.forEach(c=>B.redraw(c));B.relay();news=0;
  if(!B.connected)B.toast('Measurements added. Suggestions wait until an AI connects.');pane();rcb();B.badge();shelfDraw();if(props.length)setTimeout(()=>focus(0),calm?0:700);else B.fit(500)}
const chip=(c,t)=>`<b>${esc(short(nm(c),44))}</b><br><span class="sub">${t}</span>`;
// each proposal: what it says, and how to do it. do() returns how to undo it.
function makeProps(){const P=[],g=i=>byId[i],add=(id,p)=>{if(g(id))P.push({id,...p})};
  const a11=g('a11'),a9=g('a9'),b3=g('b3'),i2=g('i2'),d2=g('d2'),d5=g('d5'),e4=g('e4'),c6=g('c6');
  add('a11',{kd:'Worked',k:'fix',t:'The index fixed the checkout',why:'Same 1,500 users, same script. The only change that touches checkout is the index, and the pool never went above 11 of 50.',a:chip(a11,'Not tried yet'),b:chip(a11,'Worked. 4.2 s to 1.2 s'),tag:['Worked?','fix'],do:()=>set(a11,{s:'done',b:'Checkout p90 went from 4.2 s to 1.2 s at 1,500 users.',tag:null},'man','You accepted that it worked, from Stress 2')});
  add('d5',{kd:'Worked',k:'fix',t:'All injectors stayed healthy',why:'Without the listener, injector 3 used 1.4 GB and sent load for the full hour.',a:chip(d5,'Not tried yet'),b:chip(d5,'Worked. 4 GB to 1.4 GB'),tag:['Worked?','fix'],do:()=>set(d5,{s:'done',b:'Injector 3 stayed at 1.4 GB for the whole run.',tag:null},'man','You accepted that it worked, from Stress 2')});
  if(a9.s!=='out')add('a9',{kd:'Weaker',k:'sym',t:'Rule out the locks',why:'The lock waits are the same as before, and checkout is fast anyway. So they were not the reason.',a:chip(a9,'Open'),b:chip(a9,'Ruled out'),tag:['Weaker','sym'],do:()=>set(a9,{s:'out',b:'Lock waits are the same in Stress 2, and checkout is fast anyway.',tag:null},'man','You ruled it out after Stress 2')});
  if(b3.s==='open')add('b3',{kd:'Stronger',k:'evi',t:'The same two search nodes again',why:'Search is still slow, and the same two of six nodes hit 95%. That speaks for uneven shards rather than bad luck.',a:chip(b3,(b3.files||[]).length+' files for it'),b:chip(b3,((b3.files||[]).length+1)+' files for it'),tag:['Stronger','evi'],do:()=>set(b3,{files:[...(b3.files||[]),f('curve','CPU, busiest node, Stress 2','for','95% from the first minute at full load, on the same node.',{sh:'jump',max:100,to:95,u:'%',c:'hyp'})],tag:null},'man','You accepted new evidence from Stress 2')});
  if(i2&&i2.s!=='out')add('i2',{kd:'Connect',k:'thread',t:'The export had the same cause',why:'Nobody touched the export, but it dropped from 30 s to 6 s once the index was back. That makes it one problem, not two.',a:chip(i2,'A separate suggestion'),b:chip(i2,'Confirmed, and tied to the checkout index'),tag:['Same cause','fix'],do:()=>{const l=links.filter(l=>l[0]==='i2'||l[1]==='i2'),nw=[['i1','i2','chain'],['i2','a10','chain','causes']];l.forEach(x=>drop(links,x));links.push(...nw);const u=set(i2,{s:'conf',tag:null},'man','You accepted that the export has the same cause');return()=>{nw.forEach(x=>drop(links,x));links.push(...l);u()}}});
  if(d2)add('d2',{kd:'Merge',k:'mute',t:'Two cards about the same 12 minutes',why:'14:50 to 15:02 is unreliable because injector 3 was down. It is a consequence, not a second symptom.',a:chip(g('d1'),'and "'+esc(nm(d2))+'"'),b:chip(g('d1'),'with the other one stacked under it'),tag:['Merge?','sym'],do:()=>{const G=CASES.find(x=>x.c.includes(d2)),i=G.c.indexOf(d2),ls=links.filter(l=>l.includes('d2')),u=set(g('d1'),{fail:[[nm(d2),'12 of 60 min']]},'man','You merged "'+nm(d2)+'" into it');G.c.splice(i,1);d2.tag=null;remove(d2);return()=>{u();G.c.splice(i,0,d2);B.add(d2);links.push(...ls)}}});
  const hp=LOOSE.find(x=>x.t==='heap-08h.png');if(hp&&e4.s==='open')add('e4',{kd:'File found',k:'evi',t:'heap-08h.png belongs here',why:'It was loose. The clock in the picture says 05:52 and the process name is orders-svc, which matches this card.',a:'<b>heap-08h.png</b><br><span class="sub">Loose, no card</span>',b:chip(e4,'One more file for it, at 05:52'),tag:['+1 file','evi'],do:()=>{const i=LOOSE.indexOf(hp),u=set(e4,{files:[...(e4.files||[]),hp],tag:null},'man','You accepted heap-08h.png for it');if(i>=0)LOOSE.splice(i,1);shelfDraw();return()=>{u();if(i>=0)LOOSE.splice(i,0,hp);shelfDraw()}}});
  if(c6)add('c6',{kd:'Reminder',k:'sym',t:'The login fix was never put in',why:'Login failed again for 38 s, with the same memory limit as before. The recommendation is right, it just hasn\'t been done.',a:chip(c6,'One day'),b:chip(c6,'Not done yet. It failed again.'),tag:['Still open','sym'],do:()=>set(c6,{b:'Not done yet. Login failed again for 38 s in Stress 2.',tag:null},'man','You marked it as still open after Stress 2')});
  P.forEach(p=>{const c=g(p.id);p.was=c.tag;c.tag=p.tag});return P}
function focus(i){sel=i;pane();const p=props[i],c=p&&byId[p.id];if(!c)return;B.mark(p.id);const s=dif.querySelector('.pr.on');s&&s.scrollIntoView({block:'nearest'});if(innerWidth>760)B.toCard(c,480)}
function judge(i,ok,quiet){const p=props[i];if(!p||p.s!=null)return;p.s=ok?1:0;const c=byId[p.id];if(ok)p.un=p.do();else p.un=set(c,{tag:null},'man','You denied: '+p.t);
  if(byId[p.id])B.redraw(c,!quiet);if(p.id==='d2'&&byId.d1)B.redraw(byId.d1,!quiet);if(quiet)return;B.relay(byId[p.id]?p.id:'d1');rcb();pane();const n=props.findIndex((q,j)=>j>i&&q.s==null),m=n<0?props.findIndex(q=>q.s==null):n;if(m>=0)setTimeout(()=>{if(state==='review'&&!dif.hidden)focus(m)},calm?0:750);else pane()}
dif.addEventListener('click',e=>{const b=e.target.closest('button');if(!b)return;const d=b.dataset;
  if(d.p)focus(+d.p);else if(d.ok)judge(+d.ok,true);else if(d.no)judge(+d.no,false);
  else if(d.un){const p=props[+d.un];p.un();p.s=null;const c=byId[p.id];c.tag=p.tag;B.redraw(c);if(p.id==='d2')B.redraw(byId.d1);B.relay(p.id);rcb();pane()}
  else if(d.op){if(byId[d.op])B.openCard(d.op);else B.openCard('d1')}else if(d.f!=null){if(d.f&&byId[d.f]){B.mark(d.f);B.toCard(byId[d.f],480)}else B.fit(500)}
  else({x:()=>{dif.hidden=true;B.mark(null)},go:begin,skip:finishRun,fit:()=>{dif.hidden=true;B.mark(null);B.fit(600)},
    rest:()=>{props.forEach((p,i)=>judge(i,true,1));B.mark(null);all.forEach(c=>B.redraw(c));B.relay();rcb();pane();B.fit(600)},
    done:()=>{state='done';all.forEach(c=>{if(c.tag){c.tag=null;B.redraw(c)}});B.mark(null);rcb();pane();B.fit(600)},
    undo:()=>{[...props].reverse().forEach(p=>{if(p.s!=null&&p.un)p.un()});back.forEach(f=>f());props=[];facts=[];state='new';all.forEach(c=>{c.tag=null;B.redraw(c)});B.runsBar();B.mark(null);B.relay();rcb();pane();B.fit(500);B.toast('Everything is back to how it was')}}[d.d]||(()=>{}))()});

shelfDraw();rcb();
return{pick,connect,right,fix,better,
  closed(){if(state==='review'&&B.scene===9&&$('#pan').hidden){dif.hidden=false;pane()}},
  leave(){cancelAim();shutForm();$('#menu').hidden=true;dif.hidden=true;open=false;shelfDraw()},
  start(s,ms){if(s===8){open=innerWidth>760;shelfDraw();const g=CASES[1],v=B.view();if(v.w<700)B.toCard(byId.b3,ms);else{const z=Math.min(.86,(v.w-330)/g.w);B.fly({z,x:306-g.x*z,y:16-g.y*z},ms)}if(innerWidth<=760){open=true;shelfDraw()}}
    if(s===9){show();if(state==='review'&&props.length)focus(sel);else B.fit(ms)}}}
})();
