// Everything on the board without a mouse. One Tab stop for the board, arrow keys inside it.
(()=>{
const B=Big.api,{all,byId,port,world}=B,$=s=>document.querySelector(s),vis=e=>e&&!e.hidden&&e.getClientRects().length;
let kb=false,last=null,used=false; // was the last thing a key press, and which card was last in focus
addEventListener('keydown',()=>kb=true,true);addEventListener('pointerdown',()=>kb=false,true);
const live=()=>all.filter(c=>c.el&&c.el.isConnected&&!c.off),aiming=()=>world.classList.contains('linking');
const name=c=>`${B.NAME[c.h]}: ${(c.v?c.v+' ':'')+(c.t||c.b)}. ${c.s==='conf'?'Confirmed. ':c.s==='out'?'Ruled out. ':c.s==='sug'?'Suggested by the AI. ':''}${B.pile(c).length?B.pile(c).length+(B.pile(c).length>1?' files.':' file.'):''}`;
function rove(){const l=live();if(!l.length)return;if(!last||!l.includes(last))last=(B.cur&&byId[B.cur])||l[0];all.forEach(c=>{if(!c.el)return;const t=c===last?'0':'-1';if(c.el.getAttribute('tabindex')!==t)c.el.setAttribute('tabindex',t);const n=name(c);if(c.el.getAttribute('aria-label')!==n)c.el.setAttribute('aria-label',n)})}
new MutationObserver(()=>rove()).observe(world,{childList:true,subtree:true});
port.addEventListener('focusin',e=>{const c=e.target.closest('.c');if(c)used=true;if(c&&byId[c.dataset.id]!==last){last=byId[c.dataset.id];rove()}});
const go=c=>{if(!c)return;used=true;last=c;rove();c.el.focus({preventScroll:true})};
// the nearest card in a direction. Being in line counts double.
function next(c,d){const a={x:c.X??c.x,y:c.Y??c.y,h:c.hh||120},pool=live().filter(q=>q!==c&&(!aiming()||q.el.classList.contains('can')));let b=null,s=1e9;
  pool.forEach(q=>{const dx=(q.X??q.x)-a.x,dy=(q.Y??q.y)+(q.hh||120)/2-a.y-a.h/2,f=d[0]?dx*d[0]:dy*d[1],o=d[0]?Math.abs(dy):Math.abs(dx);if(f<20)return;const v=f+o*2;if(v<s){s=v;b=q}});return b}
const problem=(c,k)=>{const n=CASES.length;let i=CASES.findIndex(g=>g.c.includes(c));for(let j=0;j<n;j++){i=(i+k+n)%n;const q=CASES[i].c.find(x=>!x.off);if(q)return q}};
const typing=t=>t.matches&&t.matches('input,textarea,select,[contenteditable],[contenteditable] *');
const busy=()=>vis($('#cmp'))||vis($('#menu'))||document.querySelector('dialog[open]')||Fan.isOpen;
addEventListener('keydown',e=>{
  if(Fan.isOpen){const f=[...document.querySelectorAll('#fan .fp')],i=f.indexOf(document.activeElement),k={ArrowRight:1,ArrowLeft:-1}[e.key];if(k){e.preventDefault();e.stopImmediatePropagation();f[(i+k+f.length)%f.length].focus()}return}
  if(e.ctrlKey||e.metaKey||e.altKey||typing(e.target))return;
  if(e.key==='?'&&!document.querySelector('dialog[open]')){e.preventDefault();return help()}
  const m=$('#menu');if(vis(m)){const b=[...m.querySelectorAll('button')],i=b.indexOf(document.activeElement),k={ArrowDown:1,ArrowUp:-1}[e.key];if(k){e.preventDefault();b[(i+k+b.length)%b.length].focus()}if(e.key==='Escape'){e.stopImmediatePropagation();m.hidden=true}return}
  const tb=e.target.closest&&e.target.closest('[role=tab]');if(tb&&/^Arrow(Left|Right)$/.test(e.key)){e.preventDefault();const t=[...tb.parentNode.children],n=t[(t.indexOf(tb)+(e.key==='ArrowRight'?1:-1)+t.length)%t.length].dataset.tab;tb.parentNode.querySelector(`[data-tab="${n}"]`).click();document.querySelector(`[role=tab][data-tab="${n}"]`)?.focus();return}
  if($('#full').hidden||busy())return;
  const el=e.target.closest&&e.target.closest('.c'),c=el&&e.target===el?byId[el.dataset.id]:null,d={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
  if(e.key==='/'){e.preventDefault();const q=$('#q');vis(q)&&q.focus();return}
  if(e.target===document.body||c||port.contains(e.target)){const z={'+':1.3,'=':1.3,'-':.77}[e.key];if(z){e.preventDefault();$(`.z [data-z="${z===1.3?1.3:'.77'}"]`).click();return}if(e.key==='0'){e.preventDefault();$('.z [data-z=f]').click();return}
    if(d&&!c&&(e.target===document.body||e.target===port)){e.preventDefault();return go(last||live()[0])}}
  if(!c)return;
  if(d){e.preventDefault();return go(next(c,d))}
  if(e.key==='PageDown'||e.key==='PageUp'){e.preventDefault();return go(problem(c,e.key==='PageDown'?1:-1))}
  if((e.key==='Enter'||e.key===' ')&&aiming()){e.preventDefault();e.stopImmediatePropagation();el.click();return}
  if(e.key.toLowerCase()==='f'){const k=el.querySelector('.deck');if(k){e.preventDefault();k.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}))}else B.toast('No files on this card yet');return}
  if(e.key.toLowerCase()==='c'){e.preventDefault();Edit.connect(c);setTimeout(()=>go(c),30)}
},true);
// panels: focus goes in when a key opened them, and back to the card when they close
const focusable='button:not([disabled]),input:not([hidden]),select,textarea,[tabindex="0"],a[href]',inside=p=>[...p.querySelectorAll(focusable)].filter(vis);
for(const id of['pan','dif','ai','rev','cmp','menu','shelf']){const p=$('#'+id);let from=null,was=p.hidden;
  new MutationObserver(()=>{if(p.hidden===was)return;was=p.hidden;if(!p.hidden){from=document.activeElement;if(kb||id==='cmp')setTimeout(()=>{if(p.contains(document.activeElement))return;const f=inside(p);(id==='cmp'?p.querySelector('.b.m'):id==='rev'?p.querySelector('.b.m'):id==='pan'?p.querySelector('.row .b'):f[0])?.focus({preventScroll:true})},0)}
    else if(kb&&(document.activeElement===document.body||p.contains(document.activeElement))){const t=from&&from.isConnected&&vis(from)&&from!==document.body?from:id==='pan'&&used&&last?last.el:null;t&&t.focus({preventScroll:true})}}).observe(p,{attributes:true,attributeFilter:['hidden']})}
// a dialog keeps Tab inside
$('#cmp').addEventListener('keydown',e=>{if(e.key!=='Tab')return;const f=inside($('#cmp')),a=f[0],z=f[f.length-1];if(e.shiftKey&&document.activeElement===a){e.preventDefault();z.focus()}else if(!e.shiftKey&&document.activeElement===z){e.preventDefault();a.focus()}},true);
// the list of keys
const K=[['Move between cards','←','↑','→','↓'],['Next or last problem','Page Down','Page Up'],['Open the card','Enter'],['Fan out its files','F'],['Connect it to another card','C'],['Move the card','Alt','+','arrow'],['New card','N'],['Find a card','/'],['Zoom in, out, fit','+','−','0'],['Undo','Ctrl','+','Z'],['Review: accept, deny, later','A','D','S'],['Close whatever is open','Esc']];
function help(){const d=$('#keys');d.innerHTML=`<div class="in1"><div class="top"><h2 id="kh">Keys</h2><button class="ic" aria-label="Close" style="border:0;color:inherit">${B.ic('x',18)}</button></div><dl>${K.map(r=>`<dt>${r.slice(1).map((k,i,a)=>k==='+'&&i===1?'<span>+</span>':`<kbd>${k}</kbd>`).join('')}</dt><dd>${r[0]}</dd>`).join('')}</dl></div>`;d.querySelector('button').onclick=()=>d.close();d.onclick=e=>{if(e.target===d)d.close()};d.showModal()}
const h=document.createElement('button');h.className='b pop add hlp';h.textContent='Keys';h.onclick=help;$('.tools').append(h);
rove();
})();
