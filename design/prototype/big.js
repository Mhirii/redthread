// The full-size board, the opened card and the AI. All data comes from case.js.
const Big=(()=>{
const $=s=>document.querySelector(s),calm=matchMedia('(prefers-reduced-motion:reduce)').matches;
const NAME={sym:'Symptom',hyp:'Hypothesis',rc:'Root cause',rec:'Recommendation',chg:'Change',que:'Open question',note:'Note'},COL={sym:0,chg:0,hyp:1,rc:2,que:2,rec:3,note:3};
const ROMAN=['I','II','III','IV','V','VI','VII','VIII','IX'];
const look=()=>document.body.dataset.look,num=i=>look()==='clean'?i+1:ROMAN[i],word=n=>n+(look()==='clean'?' file':' plate')+(n>1?'s':'');
const ic=(n,s=15)=>`<svg aria-hidden="true" width="${s}" height="${s}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" style="flex:none">${ART.ic[n==='rec'?'fix':n]}</svg>`;
const esc=s=>String(s).replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const byId={},all=[];CASES.forEach((g,gi)=>g.c.forEach((c,i)=>{c.g=gi;c.s=c.s||(c.h==='rec'?'open':'');c.vis=c.vis||'Internal';byId[c.id]=c;all.push(c)}));
const seed=s=>{let h=7;for(const c of s)h=h*31+c.charCodeAt(0)|0;return()=>((h=h*1103515245+12345|0)>>>16&32767)/32768};
// links both ways, with the words for each direction
const links=[];all.forEach(c=>{(c.to||[]).forEach(t=>links.push([c.id,t,'chain']));(c.link||[]).forEach(t=>links.push([c.id,t,'']))});
const conf=id=>{const c=byId[id];return c.h==='sym'||c.h==='rec'||c.s==='conf'};
const red=l=>l[2]==='chain'&&conf(l[0])&&conf(l[1])&&byId[l[0]].h!=='rec';
const WORD={supports:['speaks for it','supported by'],against:['speaks against it','contradicted by'],causes:['caused by','explains it'],fixes:['fixes it','fixed by'],answers:['answers it','answered by'],needs:['depends on the answer','needed for'],same:['same problem','same problem'],affects:['changed before it','changed before']};
const rel=(a,b)=>{const own=links.find(l=>l[3]&&(l[0]===a.id&&l[1]===b.id||l[1]===a.id&&l[0]===b.id));if(own)return WORD[own[3]][own[0]===a.id?0:1];const x=a.h,y=b.h;if(y==='rec')return'fixes it';if(x==='rec')return'fixed by this';if(y==='rc')return x==='rc'?'same cause':'caused by';if(x==='rc'&&(y==='hyp'||y==='sym'))return'causes';if(y==='que')return'depends on the answer';if(y==='chg')return'changed before';if(y==='hyp'&&x==='sym')return byId[b.id].s==='conf'?'explained by':byId[b.id].s==='out'?'ruled out':'maybe because of';if(y==='sym')return x==='sym'?'same time':a.s==='conf'?'explained by this':a.s==='out'?'not the reason':'might explain it';return'related'};
const near=id=>[...new Set(links.filter(l=>l[0]===id||l[1]===id).map(l=>l[0]===id?l[1]:l[0]))];

let connected=true,tasks=[];
// ---- pictures of files
const tx=(x,y,t,c='mute',s=11,a='start',w=400)=>`<text x="${x}" y="${y}" font-size="${s}" font-weight="${w}" text-anchor="${a}" fill="${tok(c)}">${esc(t)}</text>`;
function shape(o,rnd,n=34){const p=[];for(let i=0;i<=n;i++){const x=i/n,q=(rnd()-.5)*.05;let y;
  if(o.sh==='jump')y=x<.5?.16+.12*x+Math.max(0,x-.32)*3.4*(1-.28)+q:1+(o.lim===o.to?0:q*.5);else if(o.sh==='climb')y=.1+.9*Math.min(1,Math.pow(x,.8))+q*.6;else if(o.sh==='saw')y=.55+.45*((x*7)%1)+q;else y=.94+q*2;p.push([x,Math.min(y,1.02)*o.to])}return p}
function draw(f){const o=f.o,rnd=seed(f.t+f.c);let s='';
  if(f.k==='curve'){const c=`${tok(o.c||'evi')}`,X=x=>34+x*244,Y=v=>126-v/o.max*108,p=shape(o,rnd),d=p.map(q=>X(q[0]).toFixed(1)+' '+Y(q[1]).toFixed(1)).join('L');
    for(const v of[0,.5,1])s+=`<path d="M34 ${Y(v*(o.lim||o.max))}H278" stroke="var(--border-card)"/>`+tx(29,Y(v*(o.lim||o.max))+4,Math.round(v*(o.lim||o.max)*10)/10+(o.u||''),v===1&&o.lim?'text':'mute',o.u&&o.u.length>2?9:11,'end',v===1&&o.lim?600:400);
    s+=`<path d="M${d}V126H34Z" fill="${c}" opacity=".15"/>`+(o.lim?`<path d="M34 ${Y(o.lim)}H278" stroke="var(--ink)" stroke-dasharray="3 3"/>`:'')+`<path d="M${d}" stroke="${c}" stroke-width="2" stroke-linejoin="round"/>`;
    if(o.sh==='jump')s+=`<path d="M${X(.44)} ${Y(o.to)+4}C${X(.44)} ${Y(o.to)-16} ${X(.55)} ${Y(o.to)-14} ${X(.57)} ${Y(o.to)-5}S${X(.52)} ${Y(o.to)+17} ${X(.47)} ${Y(o.to)+13}S${X(.42)} ${Y(o.to)-2} ${X(.46)} ${Y(o.to)-9}" stroke="var(--cause)" stroke-width="2" stroke-linecap="round"/>`;
    s+=tx(X(.02),144,'start')+tx(X(.98),144,'end','mute',11,'end')}
  if(f.k==='log'||f.k==='code')o.l.forEach((l,i)=>{const y=26+i*24;if(l[2])s+=`<rect x="4" y="${y-16}" width="280" height="22" rx="3" fill="var(--cause)" opacity=".13"/>`;s+=f.k==='log'?tx(10,y,l[0],'mute',12)+tx(72,y,l[1],l[2]?'thread':'text',12,'start',l[2]?600:400):tx(12,y,l[0]==='+'?'+':'','fix',13,'start',600)+tx(28,y,l[1],l[2]?'thread':'text',13,'start',l[2]?600:400)});
  if(f.k==='trace')o.r.forEach((r,i)=>{const y=14+i*32,x=104+r[1]*1.16,w=Math.max(r[2]*1.16,3);s+=tx(8,y+12,r[0],'text')+`<rect x="${x}" y="${y}" width="${w}" height="16" rx="3" fill="${tok(r[3])}"/>`+tx(x+w+5,y+12,r[4],'mute')});
  if(f.k==='kv')o.v.forEach((r,i)=>{const y=34+i*42;s+=tx(12,y,r[0],'mute',13)+tx(276,y+2,r[1],r[2]?'thread':'text',20,'end',600)+(i?`<path d="M12 ${y-24}H276" stroke="var(--border-card)"/>`:'')});
  if(f.k==='bars'){const m=Math.max(...o.b.map(b=>b[1])),h=Math.min(34,120/o.b.length);o.b.forEach((r,i)=>{const y=18+i*42;s+=tx(12,y+17,r[0],'text',13)+`<rect x="66" y="${y}" width="${r[1]/m*150}" height="26" rx="3" fill="${tok(r[2]?'sym':'mute')}" opacity="${r[2]?1:.6}"/>`+tx(72+r[1]/m*150,y+18,r[1]+(o.u||''),'text',13,'start',600)})}
  if(f.k==='heat'){for(let r=0;r<5;r++)for(let c=0;c<14;c++)s+=`<rect x="${34+c*17.4}" y="${10+r*22}" width="15.8" height="20" rx="2" fill="var(--symptom)" opacity="${Math.min(1,Math.max(.07,(c-6+(4-r)*.8+rnd()*1.4-1.4)/6)).toFixed(2)}"/>`;s+=tx(28,24,'high','mute',11,'end')+tx(28,112,'low','mute',11,'end')+tx(34,142,'200 users')+tx(276,142,'1,500 users','mute',11,'end')}
  if(f.k==='plan'){const B=(x,y,w,a,b,h)=>`<rect x="${x}" y="${y}" width="${w}" height="38" rx="5" fill="${tok(h?'rc':'card')}" stroke="${tok(h?'thread':'mute')}"/>`+tx(x+10,y+16,a,'text',12,'start',600)+tx(x+10,y+30,b,h?'thread':'mute');s=`<path d="M144 48v10M74 68v-10h140v10M214 106v8" stroke="var(--ink-muted)"/>`+B(84,10,120,'Sort','12 rows')+B(14,68,120,'Index scan','customers, 1 row')+B(150,68,128,'Full scan','orders, 4.1 M rows',1)+tx(214,128,'no index to use','thread',12,'middle')}
  if(f.k==='img')s+=`<image href="${f.o.src}" x="0" y="0" width="288" height="152" preserveAspectRatio="xMidYMid meet"/>`;
  if(f.mark)s+=`<path d="${f.mark}" stroke="var(--cause)" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>`;
  return`<svg role="img" aria-label="${esc(f.t+'. '+f.c)}" viewBox="0 0 288 152" fill="none">${s}</svg>`}
const side=f=>f.s==='ai'?`<span class="st k-evi">${connected?'<span class="dotp"></span>AI is reading':'Waiting for an AI'}</span>`:(f.ai?`<span class="st k-mute" title="Read by the AI" style="margin-right:var(--space-6)">${ic('bot',13)}</span>`:'')+side0(f);
const side0=f=>f.s==='for'?`<span class="st k-fix">${ic('check',13)}for</span>`:f.s==='against'?`<span class="st k-sym">${ic('x',13)}against</span>`:'';
const plate=(f,i)=>`<div class="pf"><div class="c1"><b><em>${num(i)}</em>${esc(f.t)}</b>${side(f)}</div>${draw(f)}</div>`;

// ---- a card on the board
const man=ic('man',14),bot=ic('bot',14);
function status(c){if(c.s==='conf')return`<span class="st ${c.h==='rc'?'k-thread':'k-fix'}">${ic('check',13)}Confirmed</span>`;if(c.s==='out')return`<span class="st k-mute">${ic('x',13)}Ruled out</span>`;if(c.s==='sug')return`<span class="st" style="color:var(--k)">Suggested by AI</span>`;if(c.h==='hyp')return'<span class="st k-hyp">Open</span>';if(c.h==='rc')return'<span class="st k-thread">Not confirmed yet</span>';if(c.h==='que')return c.ans?`<span class="st k-fix">${ic('check',13)}Answered</span>`:'<span class="st k-mute">Needs an answer</span>';if(c.h==='rec'&&c.s==='done')return`<span class="st k-fix">${ic('check',13)}Worked</span>`;if(c.h==='rec')return`<span class="st k-fix">${c.eff?c.eff:''}</span>`;return''}
const count=c=>{const a=(c.files||[]).filter(f=>f.s==='for').length,b=(c.files||[]).filter(f=>f.s==='against').length;return c.h==='hyp'?(a?`<b class="k-fix" style="font-weight:500">${a} for</b>`:'')+(b?`<b class="k-sym" style="font-weight:500">${b} against</b>`:''):''};
function spark(c){if(!c.m)return'';const m=Math.max(...c.m,c.lim||0)*1.05,Y=v=>42-v/m*38,p=c.m.map((v,i)=>[i*250/(c.m.length-1),Y(v)]);return`<svg class="sp" aria-hidden="true" viewBox="0 0 250 44" preserveAspectRatio="none" fill="none">${c.lim?`<path d="M0 ${Y(c.lim)}H250" stroke="var(--ink-muted)" stroke-dasharray="3 4" vector-effect="non-scaling-stroke"/>`:''}<path d="M${p.map(q=>q.join(' ')).join('L')}" stroke="var(--symptom)" stroke-width="2" vector-effect="non-scaling-stroke" stroke-linejoin="round"/></svg>`}
const pile=c=>[...(c.files||[]),...(c.fail||[])];
function inner(c){const n=pile(c).length,t=tasks.find(t=>t.id===c.id&&!t.done&&connected);
  return`<div class="hd"><span class="ty">${ic(c.h)}<span>${NAME[c.h]}</span></span><span>${c.w||(c.vis==='Private'?ic('lock',14):'')}</span></div>`
  +(c.v?`<div class="val"><b>${c.v}</b><i style="font-style:normal"${c.fixed?' class="k-fix"':''}>${c.fixed||c.o}</i></div>`:'')+(c.t?`<h3>${esc(c.t)}</h3>`:'')+spark(c)+(c.b?`<p>${esc(c.ans?'Answer: '+c.ans:c.b)}</p>`:'')
  +(t?`<div class="reading">${bot}${t.steps[t.at]}</div>`:'')
  +(c.h==='sym'||c.h==='chg'||c.h==='note'?'':`<div class="ft"><span>${status(c)}</span><span>${count(c)}${c.h==='rc'&&c.s==='conf'?'':c.by==='bot'?bot:man}</span></div>`)
  +(c.h==='rc'&&c.s==='conf'?`<div class="seal">${ART.rosette}${ic('check',16)}</div>`:'')+(c.s==='out'?'<div class="stamp">Ruled out</div>':'')
  +(n?`<div class="deck ${n===1?'one':n===2?'two':''}" role="button" tabindex="-1" title="Fan out"><span>${c.files?esc(c.files[0].t):'Failed after it'}</span><span>${c.files?word(n):n+' actions'}</span></div>`:'')
  +(c.tag?`<div class="tag t-${c.tag[1]}">${c.tag[0]}</div>`:'')+'<span class="hnd" title="Drag to connect"></span>'}

// ---- layout: ideas flow left to right inside a case, cases are packed in rows
const W=280,GX=76,GY=30;let WW=0,WH=0,cam={x:0,y:0,z:1},cur=null,level='';
const world=$('#world'),port=$('#port');
function render(){
  world.innerHTML='<svg class="t" id="under"></svg>'+CASES.map((g,i)=>`<button class="grp" data-g="${i}" tabindex="-1"></button>`).join('')+all.map(c=>{const r=seed(c.id)();return`<article class="c ${c.h} ${c.s}" data-id="${c.id}" tabindex="-1" role="group" aria-roledescription="card" style="--r:${((r-.5)*2.2).toFixed(2)}deg">${inner(c)}</article>`}).join('')+'<svg class="t" id="over"></svg>';
  all.forEach(c=>c.el=world.querySelector(`[data-id=${c.id}]`));layout(true);
}
// Cards keep a place inside their case (rx, ry). The board arranges a case once. After that it only
// nudges: a card you moved, or one that grew, pushes away what it touches and nothing else.
const CW=4*W+3*GX+72,HEAD=178,GAP=80,full=c=>c.hh+(pile(c).length?40:0),cols=()=>view().w<700&&innerWidth<760?1:3;
function auto(g,keep){
  const col=[0,1,2,3].map(k=>g.c.filter(c=>COL[c.h]===k)).filter(a=>a.length);if(!col.length)return;
  if(col[0].length>3&&col.length===2){col.push(col[0].splice(2));col.splice(1,0,col.pop())}
  const held=keep?g.c.filter(c=>c.hand).map(c=>[c,c.rx,c.ry]):[],hs=col.map(a=>a.reduce((s,c)=>s+full(c)+GY,-GY)),mh=Math.max(...hs);
  col.forEach((a,k)=>{let y=HEAD+Math.min(80,(mh-hs[k])/2);a.forEach(c=>{c.rx=36+k*(W+GX);c.ry=y;y+=full(c)+GY})});
  if(!keep)g.c.forEach(c=>c.hand=false);
  held.forEach(([c,x,y])=>{c.rx=x;c.ry=y});held.forEach(([c])=>settle(g.c,c,held.map(h=>h[0])))}
const hit=(a,b,gx=26,gy=22)=>a.rx<b.rx+W+gx&&a.rx+W+gx>b.rx&&a.ry<b.ry+full(b)+gy&&a.ry+full(a)+gy>b.ry;
// make room around one card: each neighbour takes the shortest way out that bothers the fewest others
function settle(list,act,fixed=[]){const q=[act],still=new Set([act,...fixed]),n=new Map();let guard=0;
  while(q.length&&guard++<900){const a=q.shift();for(const b of list){if(b===a||!hit(a,b))continue;if(still.has(b)){if(!still.has(a)&&!q.includes(b))q.push(b);continue}
    const times=(n.get(b)||0)+1;n.set(b,times);const ways=[[b.rx,a.ry+full(a)+GY]];
    if(times<3){ways.push([b.rx,a.ry-full(b)-GY]);if(times<2)ways.push([a.rx+W+GX/2,b.ry],[a.rx-W-GX/2,b.ry])}
    const ok=ways.filter(w=>w[1]>=HEAD&&w[0]>=36&&w[0]<=CW-36-W).map(w=>{const t={...b,rx:w[0],ry:w[1]};return[Math.abs(w[0]-b.rx)*1.5+Math.abs(w[1]-b.ry)+list.filter(o=>o!==b&&o!==a&&hit(t,o)).length*170,w]}).sort((x,y)=>x[0]-y[0])[0][1];
    b.rx=ok[0];b.ry=ok[1];q.push(b)}}}
// a new card takes the first free spot in its own column, so nobody has to move for it
function spot(g,c){const k=COL[c.h];c.rx=36+k*(W+GX);c.ry=HEAD;const o=g.c.filter(b=>b!==c&&b.rx!=null);let t=0,b;while(t++<60&&(b=o.find(b=>hit(c,b))))c.ry=b.ry+full(b)+GY}
function stack(){const N=cols(),tops=Array(N).fill(0),by=Array.from({length:N},()=>[]);
  CASES.forEach((g,i)=>{g.hh=Math.max(260,...g.c.map(c=>c.ry+full(c)+36));if(g.k==null)g.k=i;g.w=CW});
  if(N>1)CASES.filter(g=>g.col==null).forEach(g=>{const h=Array(N).fill(0);CASES.forEach(o=>{if(o.col!=null)h[o.col]+=o.hh+GAP});g.col=h.indexOf(Math.min(...h))});
  [...CASES].sort((a,b)=>a.k-b.k).forEach(g=>by[N>1?g.col:0].push(g));
  by.forEach((a,k)=>a.forEach(g=>{g.x=k*(CW+GAP);g.y=tops[k];tops[k]+=g.hh+GAP;g.c.forEach(c=>{c.x=g.x+c.rx;c.y=g.y+c.ry})}));
  WW=N*CW+(N-1)*GAP;WH=Math.max(...tops)-GAP}
const frames=()=>world.querySelectorAll('.grp').forEach((e,i)=>{const g=CASES[i];if(g)e.style.cssText=`left:${g.x}px;top:${g.y}px;width:${g.w}px;height:${g.hh}px`});
function layout(anew){
  world.className='';all.forEach(c=>c.el.style.height='');all.forEach(c=>{c.lh=c.hh==null||c.lh==null?null:c.lh;c.hh=c.el.offsetHeight});
  CASES.forEach(g=>{if(!g.set||anew&&!g.c.some(c=>c.hand)){auto(g);g.set=1}
    else{g.c.filter(c=>c.rx==null).forEach(c=>spot(g,c));[...g.c].sort((a,b)=>a.ry-b.ry).forEach(c=>{if(c.lh==null||full(c)>c.lh+1)settle(g.c,c)})}
    g.c.forEach(c=>c.lh=full(c))});
  stack();frames();heads();place(1);wires();level='';paint()}

// The label of a case keeps a readable size, so it needs more room the further out you are.
// The cards of that case shrink just enough to make that room. X, Y, S is where a card is drawn.
let label=1;
function place(k){label=k;const need=44+63*k,H0=178;
  CASES.forEach(g=>{const s=need<=H0?1:(g.hh-36-need)/(g.hh-36-H0);g.c.forEach(c=>{c.S=s;c.X=g.x+36+(c.x-g.x-36)*s;c.Y=s===1?c.y:g.y+need+(c.y-g.y-H0)*s;
    c.el.style.left=c.X+'px';c.el.style.top=c.Y+'px';c.el.style.scale=s===1?'':s;c.el.style.transformOrigin=s===1?'':'0 0'})})}
function heads(){CASES.forEach((g,i)=>{const e=world.querySelector(`[data-g="${i}"]`),ok=g.c.find(c=>c.h==='rc'&&c.s==='conf'),need=g.c.filter(needs).length,open=g.c.filter(c=>c.h==='hyp'&&c.s==='open').length;
  const far1=ok&&links.find(l=>l[0]===ok.id&&byId[l[1]].h==='rc'&&red(l)&&caseOf(byId[l[1]])!==i);
  g.state=far1?'Explained: same cause as '+CASES[caseOf(byId[far1[1]])].n:ok?'Explained: '+ok.t:open?open+(open>1?' ideas open':' idea open'):'';
  e.innerHTML=`<b>${g.n}<i>${[need?need+' for you':'',g.state].filter(Boolean).join('. ')||'Nothing to do'}</i></b>`;});sizes(label)}
const sizes=k=>world.querySelectorAll('.grp').forEach((e,i)=>{const b=e.querySelector('b');if(b&&CASES[i]){b.style.transform=`scale(${k})`;b.style.maxWidth=(CASES[i].w-50)/k+'px'}});
const needs=c=>c.s==='sug'||c.h==='que'&&!c.ans;
// ---- threads
const caseOf=c=>CASES.findIndex(g=>g.c.includes(c));
function wires(){
  const u=$('#under'),o=$('#over');if(!u)return;let a='',b='';const clean=look()==='clean',pins=new Map(),far=world.classList.contains('far');
  links.forEach(l=>{const p=byId[l[0]],q=byId[l[1]];let A=p,B=q;if(A.X>B.X){A=q;B=p}
    const sameCol=Math.abs(A.X-B.X)<40;
    // a thread to another case would cross its text, so it shows only while one of its cards is selected
    if(red(l)&&caseOf(p)!==caseOf(q)){if(cur===l[0]||cur===l[1]){const x1=A.X+W*A.S,y1=A.Y+A.hh*A.S/2,x2=B.X,y2=B.Y+B.hh*B.S/2,m=(x1+x2)/2;a+=`<path d="M${x1} ${y1}C${m} ${y1} ${m} ${y2} ${x2} ${y2}" stroke="var(--thread)" stroke-width="${far?9:3}"/>`}}
    else if(red(l)){
      if(clean||far){const x1=A.X+W*A.S,y1=A.Y+A.hh*A.S/2,x2=B.X,y2=B.Y+B.hh*B.S/2,m=(x1+x2)/2;b+=`<path d="M${x1} ${y1}C${m} ${y1} ${m} ${y2} ${x2} ${y2}" stroke="var(--thread)" stroke-width="${far?9:2.4}"/>`}
      else{const x1=A.X+W*A.S-6,y1=A.Y+8,x2=B.X+8,y2=B.Y+7,d=`M${x1} ${y1}Q${(x1+x2)/2} ${Math.max(y1,y2)+34} ${x2} ${y2}`;b+=`<path d="${d}" stroke="var(--thread-shadow)" stroke-opacity=".28" stroke-width="4" transform="translate(0 5)"/><path d="${d}" stroke="var(--thread)" stroke-width="3.6"/>`;pins.set(A.id+'r',[x1,y1]);pins.set(B.id+'l',[x2,y2]);if(A.h==='hyp')pins.set(A.id+'l',[A.X+8,A.Y+7])}
    }else if(cur&&(l[0]===cur||l[1]===cur)){const x1=sameCol?A.X:A.X+W*A.S,x2=B.X,y1=A.Y+A.hh*A.S/2,y2=B.Y+B.hh*B.S/2,m=sameCol?x1-50:(x1+x2)/2,k=l[3]==='against'?'wsym':l[3]==='supports'?'wfix':p.s==='out'||q.s==='out'?'wallm':p.h==='rec'||q.h==='rec'?'wfix':'wall';
      a+=`<path d="M${x1} ${y1}C${m} ${y1} ${m} ${y2} ${x2} ${y2}" stroke="${tok(k)}" stroke-width="2.4" ${p.s==='sug'||q.s==='sug'?'stroke-dasharray="7 8"':p.s==='out'||q.s==='out'?'stroke-dasharray="2 7"':''}/>`}
  });
  if(!clean&&!far)all.forEach(c=>{if(pins.has(c.id+'l')&&pins.has(c.id+'r'))b+=`<path d="M${pins.get(c.id+'l')}L${pins.get(c.id+'r')}" stroke="var(--thread)" stroke-width="3.6"/>`});
  pins.forEach(([x,y])=>b+=`<circle cx="${x}" cy="${y+3}" r="7" fill="var(--thread-shadow)" opacity=".3"/><circle cx="${x}" cy="${y}" r="7" fill="var(--thread-pin)"/><circle cx="${x-2}" cy="${y-2.4}" r="2" fill="var(--thread-shine)" opacity=".7"/>`);
  u.innerHTML=a;o.innerHTML=b;
}
// ---- camera
let raf;const view=()=>({w:port.clientWidth,h:port.clientHeight});
function paint(){
  world.style.transform=`translate(${cam.x}px,${cam.y}px) scale(${cam.z})`;
  const l=cam.z<.34?'far':cam.z<.62?'mid':'near',k=l==='far'?Math.min(3.4,.6/cam.z*(innerWidth<760?.75:1)):l==='mid'?1.5:1,moved=Math.abs(k-label)>.004;
  if(l!==level){level=l;world.className=l;all.forEach(c=>c.el.style.height=l==='near'?'':c.hh+'px');$('#mid').classList.toggle('hidekey',l!=='far');$('#map').style.display=l==='far'?'none':'';place(k);wires()}else if(moved){place(k);wires()}
  sizes(k);
  const v=view(),s=Math.min(178/WW,112/WH);$('#mv').setAttribute('x',-cam.x/cam.z*s);$('#mv').setAttribute('y',-cam.y/cam.z*s);$('#mv').setAttribute('width',v.w/cam.z*s);$('#mv').setAttribute('height',v.h/cam.z*s);
  $('#pct').textContent=Math.round(cam.z*100)+'%';
}
function fly(t,ms=520){cancelAnimationFrame(raf);if(calm||!ms){cam=t;paint();return}const a={...cam},t0=performance.now();(function f(n){const k=Math.min(1,(n-t0)/ms),e=1-Math.pow(1-k,3);cam={x:a.x+(t.x-a.x)*e,y:a.y+(t.y-a.y)*e,z:a.z+(t.z-a.z)*e};paint();if(k<1)raf=requestAnimationFrame(f)})(t0)}
const box=(x,y,w,h,max=1,pad=36)=>{const v=view(),z=Math.min(max,(v.w-pad*2)/w,(v.h-pad*2)/h);return{z,x:(v.w-w*z)/2-x*z,y:(v.h-h*z)/2-y*z}};
const fit=ms=>{if(innerWidth<760){const z=(view().w-16)/WW;return fly({z,x:8,y:8},ms)}const t=box(0,0,WW,WH+62/Math.min(view().w/WW,view().h/WH),1,view().w<700?10:18);fly(t,ms)};
const toCard=(c,ms)=>{const v=view(),z=Math.max(cam.z,v.w<700?.8:.88);fly({z,x:v.w/2-(c.x+W/2)*z,y:Math.min(v.h/2,v.h*.42)-(c.y+c.hh/2)*z},ms)};
const toCase=(i,ms)=>{const g=CASES[i],v=view();if(v.w<700)return fly({z:.7,x:-g.x*.7+8,y:-g.y*.7+8},ms);fly(box(g.x,g.y,g.w,g.hh,1),ms)};
const zoom=(k,px,py)=>{const v=view();px=px??v.w/2;py=py??v.h/2;const z=Math.max(.1,Math.min(1.6,cam.z*k));k=z/cam.z;cam={z,x:px-(px-cam.x)*k,y:py-(py-cam.y)*k};paint()};
const ptr=new Map();let moved=0,pinch=0;
port.addEventListener('pointerdown',e=>{if(e.target.closest('.tools,.pop'))return;cancelAnimationFrame(raf);ptr.set(e.pointerId,[e.clientX,e.clientY]);if(ptr.size===1)moved=0});
addEventListener('pointermove',e=>{const p=ptr.get(e.pointerId);if(!p)return;const dx=e.clientX-p[0],dy=e.clientY-p[1];
  if(mv&&ptr.size===1){moved+=Math.abs(dx)+Math.abs(dy);ptr.set(e.pointerId,[e.clientX,e.clientY]);if(mv.live||moved>5)move(e);return}
  if(ptr.size===1){moved+=Math.abs(dx)+Math.abs(dy);if(moved>5){port.classList.add('drag');Fan.close(true);cam.x+=dx;cam.y+=dy;paint()}ptr.set(e.pointerId,[e.clientX,e.clientY])}
  else{ptr.set(e.pointerId,[e.clientX,e.clientY]);moved=99;const[a,b]=[...ptr.values()],d=Math.hypot(a[0]-b[0],a[1]-b[1]),r=port.getBoundingClientRect();if(pinch)zoom(d/pinch,(a[0]+b[0])/2-r.left,(a[1]+b[1])/2-r.top);pinch=d}});
const up=e=>{clearTimeout(press);if(mv&&ptr.has(e.pointerId))dropIt(e.type==='pointercancel');ptr.delete(e.pointerId);if(ptr.size<2)pinch=0;if(!ptr.size)port.classList.remove('drag')};addEventListener('pointerup',up);addEventListener('pointercancel',up);
port.addEventListener('wheel',e=>{e.preventDefault();Fan.close(true);cancelAnimationFrame(raf);const r=port.getBoundingClientRect();if(e.ctrlKey||Math.abs(e.deltaY)>=40&&!e.deltaX)zoom(Math.exp(-e.deltaY*(e.ctrlKey?.01:.0016)),e.clientX-r.left,e.clientY-r.top);else{cam.x-=e.deltaX;cam.y-=e.deltaY;paint()}},{passive:false});
port.addEventListener('click',e=>{if(moved>5)return;const d=e.target.closest('.deck'),c=e.target.closest('.c'),g=e.target.closest('.grp');
  if(d&&level==='near'){if(!Fan.isOpen)Fan.open(d,items(d),i=>pick(d,i),bounds())}
  else if(c){openCard(c.dataset.id)}else if(g&&level!=='near')toCase(+g.dataset.g);else if(!e.target.closest('.tools,.pop'))closeCard()});
port.addEventListener('keydown',e=>{const c=e.target.closest('.c');if(c&&e.target===c&&(e.key==='Enter'||e.key===' ')){e.preventDefault();openCard(c.dataset.id)}});
port.addEventListener('focusin',e=>{const c=e.target.closest('.c');if(c&&c.matches(':focus-visible'))toCard(byId[c.dataset.id],250);port.scrollLeft=port.scrollTop=0});
const bounds=()=>port.getBoundingClientRect(),cardOf=d=>byId[d.closest('.c').dataset.id];
const items=d=>{const c=cardOf(d);return[...(c.files||[]).map((f,i)=>({html:plate(f,i)})),...(c.fail||[]).map(x=>({short:1,html:`<div class="pf s"><span class="st k-sym">${ic('sym',14)}Follows</span><b>${x[0]}</b><span class="k-mute">${x[1]}</span></div>`}))]};
const pick=(d,i)=>{const c=cardOf(d);openCard(c.id,'case',i)};
Fan.attach(port,{sel:'.deck',items,pick,bounds});

// ---- moving by hand, with help
let mv=null,press;
const snap=()=>({c:all.map(c=>[c,c.rx,c.ry,c.hand]),g:CASES.map(g=>[g,[...g.c],g.col,g.k])});
const back=s=>{s.c.forEach(([c,x,y,h])=>{c.rx=x;c.ry=y;c.hand=h});s.g.forEach(([g,c,col,k])=>{g.c=[...c];g.col=col;g.k=k})};
const show=()=>{stack();frames();place(label);wires();paint()};
const glide=()=>{world.classList.add('room');clearTimeout(glide.t);glide.t=setTimeout(()=>{if(!mv?.live)world.classList.remove('room')},420)};
const at=e=>{const r=port.getBoundingClientRect();return[(e.clientX-r.left-cam.x)/cam.z,(e.clientY-r.top-cam.y)/cam.z]};
const undoMove=(s,cb)=>()=>{glide();back(s);show();heads();filter();cb&&cb()};
function grab(e,c,g){const[x,y]=at(e);mv={c,g,ox:x-(c?c.X:g.x),oy:y-(c?c.Y:g.y),e,s:null,live:false}}
function lift(){mv.live=true;mv.s=snap();Fan.close(true);world.classList.add('room','moving');const o=document.createElement('div');o.id='land';world.insertBefore(o,$('#under').nextSibling);mv.o=o;(mv.c?[mv.c.el]:mv.g.c.map(c=>c.el).concat(world.querySelector(`[data-g="${CASES.indexOf(mv.g)}"]`))).forEach(e=>e.classList.add('lift'));let lx=null,r=0;
  (function step(){if(!mv||!mv.live)return;const b=port.getBoundingClientRect(),e=mv.e,m=50,s=10;let dx=0,dy=0;if(e.clientX<b.left+m)dx=s;if(e.clientX>b.right-m)dx=-s;if(e.clientY<b.top+m)dy=s;if(e.clientY>b.bottom-m)dy=-s;if(dx||dy){cam.x+=dx;cam.y+=dy;paint();trial()}
    if(mv.c&&!calm){if(lx!=null)r+=((Math.max(-7,Math.min(7,(e.clientX-lx)*.5)))-r)*.16;lx=e.clientX;mv.c.el.style.setProperty('--tilt',r.toFixed(2)+'deg')}requestAnimationFrame(step)})()}
function trial(){const[px,py]=at(mv.e),x=px-mv.ox,y=py-mv.oy,c=mv.c;let guides='';
  if(c){const home=mv.s.g.find(q=>q[1].includes(c))[0],cx=x+W/2,cy=y+Math.min(60,c.hh/2),g=mv.boxes.find(b=>cx>b.x-20&&cx<b.x+b.w+20&&cy>b.y-10&&cy<b.y+b.hh+70)?.g||null;
    let key='-';if(g){const o=mv.boxes.find(b=>b.g===g);let rx=Math.max(36,Math.min(CW-36-W,x-o.x)),ry=Math.max(HEAD,y-o.y);const others=mv.s.g.find(q=>q[0]===g)[1].filter(b=>b!==c).map(b=>mv.s.c.find(q=>q[0]===b)),tol=16/cam.z;
      const near=(v,list)=>{let b=null;list.forEach(q=>{if(Math.abs(q-v)<tol&&(b==null||Math.abs(q-v)<Math.abs(b-v)))b=q});return b};
      const sx=near(rx,[...others.map(q=>q[1]),...[0,1,2,3].map(k=>36+k*(W+GX))]),sy=near(ry,others.map(q=>q[2]));if(sx!=null)rx=sx;if(sy!=null)ry=sy;mv.sx=sx!=null&&others.some(q=>q[1]===sx);mv.sy=sy!=null;
      rx=Math.round(rx/4)*4;ry=Math.round(ry/4)*4;key=[CASES.indexOf(g),rx,ry]+'';if(key!==mv.key){back(mv.s);if(g!==home){home.c=home.c.filter(b=>b!==c);g.c.push(c)}c.rx=rx;c.ry=ry;c.hand=true;settle(g.c,c);stack();frames();place(label)}mv.to=g}
    else if(key!==mv.key){back(mv.s);stack();frames();place(label);mv.to=null}
    mv.key=key;const o=mv.o;o.hidden=!g;if(g){o.style.cssText=`left:${c.x}px;top:${c.y}px;width:${W}px;height:${c.hh}px`;world.querySelectorAll('.grp').forEach((e,i)=>e.classList.toggle('into',CASES[i]===g&&g!==home));
      if(mv.sx)guides+=`<path d="M${c.x} ${g.y+HEAD-30}V${g.y+g.hh-16}"/>`;if(mv.sy)guides+=`<path d="M${g.x+24} ${c.y}H${g.x+g.w-24}"/>`}
    c.X=x;c.Y=y;c.el.style.left=x+'px';c.el.style.top=y+'px'}
  else{const g=mv.g,N=cols(),k=N>1?Math.max(0,Math.min(N-1,Math.floor((x+g.w/2)/(CW+GAP)))):0,peers=mv.boxes.filter(b=>b.g!==g&&(N===1||b.col===k)).sort((a,b)=>a.y-b.y),i=peers.filter(b=>b.y+b.hh/2<y+60).length,key=k+':'+i;
    if(key!==mv.key){mv.key=key;back(mv.s);if(N>1)g.col=k;const a=peers.map(b=>b.g.k);g.k=!a.length?0:i===0?a[0]-1:i===a.length?a[i-1]+1:(a[i-1]+a[i])/2;stack();frames();place(label)}
    mv.o.style.cssText=`left:${g.x}px;top:${g.y}px;width:${g.w}px;height:${g.hh}px`;const dx=x-g.x,dy=y-g.y,f=world.querySelector(`[data-g="${CASES.indexOf(g)}"]`);f.style.left=x+'px';f.style.top=y+'px';place(label);g.c.forEach(c=>{c.X+=dx;c.Y+=dy;c.el.style.left=c.X+'px';c.el.style.top=c.Y+'px'})}
  wires();$('#over').insertAdjacentHTML('beforeend',`<g class="gd">${guides}</g>`)}
function move(e){mv.e=e;if(!mv.live){if(moved<=5)return;lift();mv.boxes=CASES.map(g=>({g,x:g.x,y:g.y,w:g.w,hh:g.hh,col:g.col}))}trial()}
function dropIt(cancel){const m=mv;mv=null;if(!m)return;if(!m.live)return;const home=m.c&&m.s.g.find(q=>q[1].includes(m.c))[0];m.o.remove();world.querySelectorAll('.lift,.into').forEach(e=>e.classList.remove('lift','into'));world.classList.remove('moving');m.c&&m.c.el.style.removeProperty('--tilt');glide();
  if(cancel||m.c&&!m.to){back(m.s);show();if(!cancel)toast('Cards live inside a problem. Drop it on one.');return}
  if(m.c){m.c.g=CASES.indexOf(m.to);m.c.lh=full(m.c)}show();heads();filter();tidyB();
  if(m.c&&home!==m.to){(m.c.hist=m.c.hist||[]).push(['man',`You moved it to "${m.to.n}"`,'just now']);toast(`Moved to "${m.to.n}"`,undoMove(m.s,tidyB))}else undos.push(undoMove(m.s,tidyB))}
port.addEventListener('pointerdown',e=>{if(e.button||world.classList.contains('linking')||e.target.closest('.tools,.pop,.hnd'))return;const ce=e.target.closest('.c'),b=e.target.closest('.grp b'),c=ce&&level!=='far'?byId[ce.dataset.id]:null,g=!ce&&b?CASES[+b.parentNode.dataset.g]:null;if(!c&&!g)return;
  if(e.pointerType==='touch'){clearTimeout(press);press=setTimeout(()=>{if(moved<8&&ptr.size===1){grab(e,c,g);moved=9;try{navigator.vibrate&&navigator.vibrate(12)}catch{}move(e)}},380)}else grab(e,c,g)});
addEventListener('keydown',e=>{if($('#full').hidden)return;if(e.key==='Escape'&&mv?.live){dropIt(true);moved=9;e.stopImmediatePropagation();return}
  if(e.target.matches('input,textarea,select,[contenteditable]'))return;
  if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='z'&&!e.shiftKey){e.preventDefault();const u=undos.pop();if(u){u();$('#toast').classList.remove('on')}else toast('Nothing to undo');return}
  const d={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key],t=e.target.closest&&e.target.closest('.c');if(d&&e.altKey&&t&&level!=='far'){e.preventDefault();const c=byId[t.dataset.id],g=CASES.find(g=>g.c.includes(c)),s0=snap();c.rx=Math.max(36,Math.min(CW-36-W,c.rx+d[0]*(W+GX)/4));c.ry=Math.max(HEAD,c.ry+d[1]*48);c.hand=true;settle(g.c,c);glide();show();tidyB();undos.push(undoMove(s0,tidyB))}},true);
// tidy up: rows again, but what you placed stays unless you say so
const tidy=document.createElement('button');tidy.className='b pop add';tidy.textContent='Tidy up';$('.tools').append(tidy);
const tidyB=()=>tidy.hidden=!all.some(c=>c.hand)&&!CASES.some(g=>g.loose);
function tidyUp(allOf){const s0=snap(),n=all.filter(c=>c.hand).length;glide();CASES.forEach(g=>{auto(g,!allOf);g.loose=0});show();filter();tidyB();toast(allOf||!n?'Everything is back in rows':`Tidied up. The ${n>1?n+' cards':'card'} you placed stayed put.`,undoMove(s0,tidyB),!allOf&&n?['Move '+(n>1?'those':'it')+' too',()=>tidyUp(true)]:null)}
tidy.onclick=()=>tidyUp(false);tidyB();

// ---- filters
const flt={run:-1,q:'',me:false};
function filter(){const keep=cur?new Set([cur,...near(cur)]):null;
  all.forEach(c=>{const off=flt.run>=0&&c.r&&!c.r.includes(flt.run)||flt.run>=0&&!c.r&&!near(c.id).some(n=>byId[n].r&&byId[n].r.includes(flt.run))||flt.me&&!needs(c)||flt.q&&!((c.t||'')+c.b+(c.v||'')).toLowerCase().includes(flt.q);
    c.off=off;c.el.classList.toggle('dim',!!off&&c.id!==cur);c.el.classList.toggle('soft',!off&&!!keep&&!keep.has(c.id));c.el.classList.toggle('sel',c.id===cur)});
  $('#over').style.opacity=flt.me||flt.q?.15:flt.run>=0?.45:1;
  const n=all.filter(needs).length;$('#me').innerHTML=`<span class="n">${n}</span> for you`;$('#me').setAttribute('aria-pressed',flt.me);
  document.querySelectorAll('.runs [data-r]').forEach(b=>b.setAttribute('aria-pressed',+b.dataset.r===flt.run));
  const s=Math.min(178/WW,112/WH);$('#mc').innerHTML=all.map(c=>`<rect x="${c.x*s}" y="${c.y*s}" width="${W*s}" height="${Math.max(2,c.hh*s)}" rx=".6" fill="${tok(c.h==='rc'?'string':c.h==='rec'?'fix':c.h==='note'||c.s==='out'?'mute':c.h)}" opacity="${c.off?.12:c.s==='out'?.4:.95}"/>`).join('')}
const runsBar=()=>$('.runs').innerHTML=['All runs',...RUNS.map(r=>r[0])].map((r,i)=>`<button data-r="${i-1}">${r}</button>`).join('')+`<button data-new aria-label="New run" title="New run">+ New run</button>`;runsBar();
$('.runs').onclick=e=>{const b=e.target.closest('button');if(!b)return;if(b.dataset.new!=null)return goScene(7);flt.run=+b.dataset.r;filter()};
$('#me').onclick=()=>{flt.me=!flt.me;filter();if(flt.me)fit()};
$('#q').oninput=e=>{flt.q=e.target.value.trim().toLowerCase();filter()};
$('#q').onkeydown=e=>{if(e.key==='Enter'){const c=all.find(c=>!c.off);if(c)openCard(c.id)}if(e.key==='Escape'){e.target.value='';flt.q='';filter()}e.stopPropagation()};
$('.z').onclick=e=>{const k=e.target.closest('button')?.dataset.z;if(k==='f')fit();else if(k)zoom(+k)};
$('#map').onclick=e=>{const r=$('#map').getBoundingClientRect(),s=Math.min(178/WW,112/WH),v=view(),z=Math.max(cam.z,.5);fly({z,x:v.w/2-(e.clientX-r.left)/s*z,y:v.h/2-(e.clientY-r.top)/s*z})};

// ---- change something, keep everything in step, allow undo
let toastT;const undos=[];function toast(s,undo,extra){const t=$('#toast');t.textContent=s+' ';const add=(l,f)=>{const b=document.createElement('button');b.textContent=l;b.style.cssText='margin-left:var(--space-8);border:0;background:none;font-weight:600;text-decoration:underline;color:inherit';b.onclick=()=>{t.classList.remove('on');t.style.pointerEvents='none';f()};t.append(b)};
  if(undo){undos.push(undo);if(undos.length>60)undos.shift();add('Undo',()=>{const i=undos.lastIndexOf(undo);if(i>=0)undos.splice(i,1);undo()})}if(extra)add(...extra);const act=undo||extra;t.classList.add('on');t.style.pointerEvents=act?'auto':'none';clearTimeout(toastT);toastT=setTimeout(()=>{t.classList.remove('on');t.style.pointerEvents='none'},extra?8000:undo?5000:2200)}
function redraw(c,fresh){c.el.className='c '+c.h+' '+c.s+(tasks.some(t=>t.id===c.id&&!t.done)&&connected?' busy':'');c.el.style.height='';c.el.innerHTML=inner(c);if(level!=='near')c.el.style.height=c.hh+'px';if(fresh)c.el.classList.add('fresh');heads();level==='far'||paint();wires();filter();paint()}
function change(c,p,msg,log){const old={};for(const k in p)old[k]=c[k];Object.assign(c,p);(c.hist=c.hist||[]).push(['man',log||msg,'just now']);redraw(c,true);if(cur===c.id)panel();toast(msg,()=>{Object.assign(c,old);c.hist.pop();redraw(c);if(cur===c.id)panel()})}

// ---- the opened card
let tab='case',sel=0;const pan=$('#pan');
function openCard(id,t='case',i=0){Fan.close(true);stopReview();const was=cur;cur=id;tab=t;sel=i;$('#ai').hidden=true;$('#dif').hidden=true;pan.hidden=false;panel();filter();wires();toCard(byId[id],was?380:520)}
function closeCard(){if(!cur)return;cur=null;pan.hidden=true;filter();wires();paint();Edit.closed()}
function panel(){const c=byId[cur],n=(TALK[c.id]||[]).length,who=c.by==='bot'?bot+(c.s==='sug'?'Suggested by AI':'Found by AI'):man+(c.id==='a6'?'You and Lena':'You');
  let act='';
  if(c.s==='sug')act=`<button class="b m" data-a="accept">Accept</button><button class="b" data-a="deny">Deny</button>`;
  else if(c.h==='hyp'||c.h==='rc')act=c.s==='open'||c.s===''?`<button class="b ${c.h==='rc'?'red':'m'}" data-a="confirm">Confirm</button><button class="b" data-a="out">Rule out</button>`:`<button class="b" data-a="reopen">Reopen</button>`;
  pan.innerHTML=`<div class="ph ${c.h}" style="--k:${tok(c.h==='rc'?'thread':c.h==='rec'?'fix':c.h)}"><div class="l"><span class="ty">${ic(c.h)}${NAME[c.h]}</span><span style="display:inline-flex;gap:var(--space-4);align-items:center">${who}</span><span class="sp1"></span><select aria-label="Who can see this" id="vis">${['Private','Internal','Client'].map(v=>`<option ${v===c.vis?'selected':''}>${v}</option>`)}</select><button class="ic" data-a="close" aria-label="Close">${ic('x',18)}</button></div>
  <h2 contenteditable="plaintext-only" spellcheck="false" aria-label="Title">${esc(c.v?c.v+' '+c.t:c.t||'Note')}</h2><p>${esc(c.b)}</p>
  <div class="row">${act}${c.h==='note'?'':`<button class="b" data-a="recheck">${bot}Recheck</button><button class="b" data-a="ask">Ask</button>`}<button class="b" data-a="conn">Connect</button><span class="sub">${c.w||''}</span></div><div id="slot"></div>
  <div class="tabs" role="tablist">${[['case',c.h==='sym'?'Measurements':c.h==='rec'?'Effect':'Evidence'],['talk','Discussion'+(n?' '+n:'')],['hist','History']].map(([k,l])=>`<button role="tab" id="tb-${k}" aria-controls="pb1" tabindex="${tab===k?0:-1}" aria-selected="${tab===k}" data-tab="${k}">${l}</button>`).join('')}</div></div>
  <div class="pb" id="pb1" role="tabpanel" aria-labelledby="tb-${tab}" tabindex="0">${tab==='case'?caseTab(c):tab==='talk'?talkTab(c):histTab(c)}</div>`;
  const cl=$('#clock');if(cl)clock(cl)}
const sec=(h,b)=>`<section><h3>${h}</h3>${b}</section>`;
const line=(c,o)=>`<button class="ln" data-go="${o.id}" style="--k:${tok(o.h==='rc'?'thread':o.h==='rec'?'fix':o.h)}"><span class="ty">${ic(o.h)}</span><span ${o.s==='out'?'style="text-decoration:line-through"':''}>${esc((o.v?o.v+' ':'')+(o.t||o.b))}</span><span class="rl">${rel(c,o)}</span></button>`;
function caseTab(c){let h='';
  if(c.why)h+=sec('Why the AI thinks so',`<div class="why" style="--k:${tok(c.h==='rc'?'thread':c.h==='rec'?'fix':c.h)}">${esc(c.why)}</div>`);
  if(c.h==='sym'&&c.m){const m=Math.max(...c.m)||1;h+=sec('In every run',c.m.map((v,i)=>`<div class="br ${c.lim&&(c.up?i>2&&v<c.lim:v>c.lim)?'hot':''}"><span>${RUNS[i][0]}</span><div style="width:${Math.max(1,v/m*100)}%"></div><span>${v}${c.u}</span></div>`).join('')+(c.lim?`<p class="sub" style="margin:var(--space-6) 0 0">${c.up?'Expected':'Allowed'}: ${c.lim}${c.u}</p>`:''))}
  if(c.fail)h+=sec('Failed because of it',`<table class="d">${c.fail.map(f=>`<tr><td>${f[0]}</td><td>${f[1]}</td></tr>`).join('')}</table>`);
  if(c.ex)h+=sec('What should change',`<table class="d"><tr><th></th><th>Now</th><th>After</th></tr>${c.ex.map(r=>`<tr><td>${r[0]}</td><td class="k-sym">${r[1]}</td><td class="k-fix"><b>${r[2]}</b></td></tr>`).join('')}</table><p class="sub" style="margin:var(--space-8) 0 0">Effort: ${c.eff}</p>`);
  if(c.ba)h+=sec('What changed',`<table class="d"><tr><th style="text-align:left">Before</th><th style="text-align:left">After</th></tr><tr><td>${c.ba[0]}</td><td style="text-align:left"><b>${c.ba[1]}</b></td></tr></table>`);
  if(c.h==='que'&&c.sugAns&&!c.ans)h+=sec('The AI found an answer',`<div class="why" style="--k:var(--question)"><p style="margin:0 0 var(--space-8);font-size:var(--text-base);line-height:var(--lead-base)">${esc(c.sugAns)}</p><button class="b m" data-a="ansok">That's the answer</button></div>`);
  if(c.h==='que')h+=sec(c.ans?'The answer':'Your answer',`<textarea id="ans" rows="2" placeholder="Type what you know">${esc(c.ans||'')}</textarea><div class="row" style="margin-top:var(--space-8)"><button class="b m" data-a="answer">Save answer</button><span class="sub">Cards that depend on it get rechecked.</span></div>`);
  if(c.h==='note')h+=sec('Text',`<textarea rows="4" id="nt" aria-label="Note">${esc(c.b)}</textarea>`);
  if(c.files){const f=c.files[sel]||c.files[0],a=c.files.filter(f=>f.s==='for').length,b=c.files.filter(f=>f.s==='against').length,x=c.files.length-a-b;
    h+=sec(c.h==='que'?'Files':[a||!x?a+' for':'',b?b+' against':'',x?x+' neither':''].filter(Boolean).join(', '),`<div class="big1">${plate(f,c.files.indexOf(f))}</div>${f.ai?`<div class="aichk">${f.better&&byId[f.better]?`<span>This looks more like <b>${esc(byId[f.better].t)}</b>.</span><button class="b m" data-a="better">Move it</button><button class="b" data-a="right">Leave it here</button>`:`<span>${ic('bot',15)} Filled in by the AI</span><button class="b" data-a="right">That's right</button><button class="b" data-a="fix">Change</button>`}</div>`:''}`+c.files.map((f,i)=>`<button class="fl" data-f="${i}" aria-pressed="${i===sel}"><span class="no">${num(i)}</span><b>${esc(f.t)}</b>${side(f)}<span class="cl">${esc(f.c)}</span></button>`).join('')+`<button class="b" data-a="add" style="margin-top:var(--space-12)">Add a file</button>`)}
  else if(c.h==='hyp'||c.h==='rc'||c.h==='sym')h+=sec('Evidence',`<p class="sub" style="margin:0 0 var(--space-8)">Nothing attached yet.</p><button class="b" data-a="add">Add a file</button>`);
  if(c.clock)h+=sec('On the same clock',`<svg id="clock" role="img" aria-label="Pool in use, requests waiting and checkout p90 on one time axis"></svg>`);
  if(c.next&&c.s==='open')h+=sec('What would settle it',`<p style="margin:0;font-size:var(--text-base);line-height:var(--lead-base)">${esc(c.next)}</p>`);
  const nb=near(c.id).map(i=>byId[i]);if(nb.length)h+=sec('Connected to',nb.map(o=>line(c,o)).join(''));
  return h}
const cites=(c,t)=>esc(t).replace(/\[(\d)\]/g,(m,d)=>c.files&&c.files[d-1]?`<button class="cite" data-cite="${d-1}">${num(d-1)}</button>`:'');
const msg=(c,m)=>`<div class="msg"><span class="av ${m[0]==='ai'?'a':''}">${m[0]==='ai'?ic('bot',16):m[0][0]}</span><span class="w"><b>${m[0]==='ai'?'Claude':m[0]}</b> ${m[1]}</span><div class="x">${cites(c,m[2])}</div></div>`;
function askFor(c){if(ASK[c.id])return ASK[c.id];const ag=(c.files||[]).map((f,i)=>[f,i]),con=ag.filter(x=>x[0].s==='against'),pro=ag.filter(x=>x[0].s==='for');
  return[['What would settle this?',c.next?'I would need this: '+c.next[0].toLowerCase()+c.next.slice(1)+' Without it, any answer from me is a guess.':c.s==='conf'?'Nothing more is needed. The evidence points one way, and nobody has objected.':'Nothing here can settle it yet. It needs a file that shows it happening, or a run without it.'],
  ['What speaks against this?',con.length?con.map(x=>x[0].c+' ['+(x[1]+1)+']').join(' '):'I found nothing against it in the files on this board. That isn\'t proof, it only means nobody has looked at everything.'],
  ['Show me the strongest evidence',pro.length?pro[0][0].c+' ['+(pro[0][1]+1)+']':'There is no file attached to this card yet, so I have nothing solid to show you.']]}
function talkTab(c){return`<div id="talk">${(TALK[c.id]||[]).map(m=>msg(c,m)).join('')||'<p class="sub" style="margin:0 0 var(--space-12)">Nobody has said anything about this yet.</p>'}</div><textarea id="say" rows="2" placeholder="Write to your team, or ask the AI" aria-label="Message"></textarea><div class="row" style="margin-top:var(--space-8)"><button class="b m" data-a="askai">Ask the AI</button><button class="b" data-a="post">Post to the team</button></div><div class="chips">${askFor(c).map((a,i)=>`<button class="b" data-q="${i}">${a[0]}</button>`).join('')}</div>`}
function histTab(c){const h=[...(HIST[c.id]||[[c.by,c.by==='bot'?'Found by the AI after the upload':'You added this','Thursday 15:02']]),...(c.hist||[])];return h.map(x=>`<div class="msg"><span class="av ${x[0]==='bot'?'a':''}">${ic(x[0],16)}</span><span class="x" style="grid-row:auto">${esc(x[1])}</span><span class="w">${x[2]}</span></div>`).reverse().join('')}
function answer(c,q,a){(TALK[c.id]=TALK[c.id]||[]).push(['You','just now',q]);const id=c.id;
  if(!connected){tasks.push({id,name:'Answer: '+q,queued:1,steps:['Waiting for an AI'],at:0});badge();panel();toast('Waiting in line until an AI connects');return}
  panel();const box=$('#talk'),m=['ai','just now',''];box.insertAdjacentHTML('beforeend',msg(c,['ai','is reading the files','']));const x=box.lastChild,out=x.querySelector('.x'),w=a.split(/(?<= )/);let i=0;x.scrollIntoView({block:'nearest'});
  const go=()=>{if(calm)i=w.length;else i+=2;m[2]=w.slice(0,i).join('');if(cur===id&&out.isConnected){out.innerHTML=cites(c,m[2]);x.querySelector('.w').innerHTML='<b>Claude</b> just now';out.scrollIntoView({block:'nearest'})}if(i<w.length)setTimeout(go,45);else TALK[id].push(['ai','just now',a])};setTimeout(go,calm?0:900)}
pan.addEventListener('click',e=>{const b=e.target.closest('button');if(!b||!cur)return;const c=byId[cur],d=b.dataset;
  if(d.tab){tab=d.tab;panel()}else if(d.go)openCard(d.go);else if(d.f!=null){sel=+d.f;const y=$('.pb').scrollTop;panel();$('.pb').scrollTop=y;$('.big1').scrollIntoView({block:'nearest'})}
  else if(d.cite!=null){sel=+d.cite;tab='case';panel()}else if(d.q!=null){const q=askFor(c)[d.q];answer(c,q[0],q[1])}
  else({close:closeCard,accept:()=>decide(c,1),deny:()=>decide(c,0),
    confirm:()=>change(c,{s:'conf'},c.h==='rc'?'Root cause confirmed':'Confirmed','You confirmed it'),reopen:()=>change(c,{s:'open'},'Open again','You reopened it'),
    out:()=>{$('#slot').innerHTML='<div style="margin-top:var(--space-12)"><input id="rs" placeholder="Why not? One line is enough" aria-label="Reason"><div class="row" style="margin-top:var(--space-8)"><button class="b m" data-a="out2">Rule it out</button><button class="b" data-a="nope">Cancel</button></div></div>';$('#slot input').focus()},
    nope:()=>$('#slot').innerHTML='',out2:()=>{const r=$('#rs').value.trim();if(!r){$('#rs').placeholder='A reason is needed, so nobody checks this again';$('#rs').focus();return}change(c,{s:'out',b:r},'Ruled out','You ruled it out: '+r)},
    recheck:()=>recheck(c),ask:()=>{tab='talk';panel();$('#say').focus()},
    askai:()=>{const q=$('#say').value.trim();if(!q)return $('#say').focus();const k=askFor(c).find(a=>a[0].toLowerCase()===q.toLowerCase());answer(c,q,k?k[1]:'This is a mock-up, so I only know the prepared questions below. In the real app I would answer from the files on this card and say so when they are not enough.')},
    post:()=>{const q=$('#say').value.trim();if(!q)return $('#say').focus();(TALK[c.id]=TALK[c.id]||[]).push(['You','just now',q]);panel()},
    answer:()=>{const q=$('#ans').value.trim();if(!q)return $('#ans').focus();change(c,{ans:q},'Answer saved','You answered: '+q);near(c.id).filter(i=>byId[i].h!=='sym').slice(0,1).forEach(i=>recheck(byId[i],1))},
    add:()=>Edit.pick(c),right:()=>Edit.right(c,sel),fix:()=>Edit.fix(c,sel),better:()=>Edit.better(c,sel),ansok:()=>change(c,{ans:c.sugAns,sugAns:null,tag:null},'Answered','You accepted the AI\'s answer: '+c.sugAns),conn:()=>Edit.connect(c)}[d.a]||(()=>{}))()});
pan.addEventListener('change',e=>{if(e.target.id!=='vis')return;const c=byId[cur];if(e.target.value==='Client'&&c.s!=='conf'&&!(c.h==='sym'||c.h==='rec'&&c.s!=='sug')){e.target.value=c.vis;$('#slot').innerHTML='<div class="warn">A client can only see checked things. Confirm this card first.</div>'}else{c.vis=e.target.value;toast(c.vis==='Client'?'The client will see this in the report':'Only '+(c.vis==='Private'?'you':'your team')+' can see this')}});
pan.addEventListener('focusout',e=>{const c=byId[cur];if(!c)return;if(e.target.matches('h2')&&!c.v&&c.h!=='note'){const t=e.target.textContent.trim();if(t&&t!==c.t)change(c,{t},'Renamed')}if(e.target.id==='nt'&&e.target.value.trim()&&e.target.value!==c.b)change(c,{b:e.target.value.trim()},'Saved')});
pan.addEventListener('keydown',e=>{if(e.target.matches('h2')&&e.key==='Enter'){e.preventDefault();e.target.blur()}});
// three measurements on one time axis, with one cursor through all of them
function clock(svg){const H=250,w=Math.max(280,svg.clientWidth),L=44,R=w-8,X=t=>L+t*(R-L),lane=[['Pool in use','evi',50,50,t=>t<.51?9+t*t*140:50],['Requests waiting','sym',360,null,t=>t<.52?0:Math.min(340,(t-.52)*1900)],['Checkout p90, s','hyp',4.6,2,t=>t<.54?.9+t*.7:Math.min(4.2,1.3+(t-.54)*26)]],hh=66;let s='';
  svg.setAttribute('viewBox',`0 0 ${w} ${H}`);svg.setAttribute('height',H);svg.style.font='12px Geist,system-ui,sans-serif';
  const at=t=>{const m=861+t*20,q=Math.floor(m),z=Math.floor((m-q)*60);return`${Math.floor(q/60)}:${String(q%60).padStart(2,'0')}:${String(z).padStart(2,'0')}`};
  lane.forEach((l,k)=>{const y0=20+k*(hh+8),Y=v=>y0+hh-v/l[2]*(hh-16),r=seed(l[0]),p=[];for(let i=0;i<=90;i++){const t=i/90;p.push(X(t).toFixed(1)+' '+Y(l[4](t)*(1+(l[4](t)<l[2]*.9||k===2?(r()-.5)*.07:0))).toFixed(1))}
    s+=`<path d="M${L} ${y0+hh}H${R}" stroke="var(--border-soft)"/>`+(l[3]&&k?`<path d="M${L} ${Y(l[3])}H${R}" stroke="var(--ink-muted)" stroke-dasharray="3 4"/><text x="${L-6}" y="${Y(l[3])+4}" text-anchor="end" fill="var(--ink-muted)">SLA</text>`:'')+`<path d="M${p.join('L')}" fill="none" stroke="${tok(l[1])}" stroke-width="2"/><text x="${L}" y="${y0+8}" fill="${tok(l[1])}" font-weight="600">${l[0]}</text><text class="rd" x="${L+130}" y="${y0+8}" fill="var(--ink)" font-weight="600"></text>`});
  const m1=X(.51);s+=`<path d="M${m1} 14V242" stroke="var(--cause)" stroke-width="1.5" stroke-dasharray="4 4"/><path id="ch" d="" stroke="var(--ink)"/><text id="ct" y="10" text-anchor="middle" font-weight="600" fill="var(--ink)"></text>`+['14:25','14:30','14:35','14:40'].map((t,i)=>`<text x="${X(.2+i*.25)}" y="248" text-anchor="middle" fill="var(--ink-muted)">${t}</text>`).join('');
  svg.innerHTML=s;const rd=svg.querySelectorAll('.rd'),set=t=>{svg.querySelector('#ch').setAttribute('d',`M${X(t)} 14V236`);const c=svg.querySelector('#ct');c.setAttribute('x',Math.max(L+20,Math.min(R-24,X(t))));c.textContent=at(t);lane.forEach((l,k)=>{const v=l[4](t);rd[k].textContent=k===2?v.toFixed(1)+' s':Math.round(v)})};set(.51);
  svg.onpointermove=e=>{const r=svg.getBoundingClientRect();set(Math.max(0,Math.min(1,((e.clientX-r.left)/r.width*w-L)/(R-L))))};svg.onpointerleave=()=>set(.51)}

// ---- the AI at work
let tick;
const mk=(id,name,steps,done)=>({id,name,steps,at:0,t:0,end:done});
function recheck(c,quiet){if(tasks.some(t=>t.id===c.id&&!t.done)){toast('Already being checked');return}
  const fs=(c.files||[]).slice(0,3).map(f=>'Reading '+f.t);tasks.unshift({...mk(c.id,'Recheck: '+(c.t||c.v),[...(fs.length?fs:['Looking for files that mention it']),'Comparing with the other runs','Looking for anything against it'],c.s==='out'?'Still ruled out. Nothing new speaks for it.':(c.files||[]).length?'Still holds. Nothing new against it.':'No file on the board can prove this yet.'),queued:!connected});
  redraw(c);if(cur===c.id)panel();badge();run();toast(connected?(quiet?'The AI is rechecking what depended on it':'The AI is rechecking this. Keep working.'):'In line until an AI connects')}
function run(){clearInterval(tick);tick=setInterval(()=>{let live=0;if(connected)tasks.forEach(t=>{if(t.done||t.queued)return;live++;t.t++;if(t.t%(t.pace||3)===0){t.at++;const c=byId[t.id];if(t.at>=t.steps.length){if(t.loop){t.at=0;t.t=0}else if(t.cb){t.done=1;t.cb()}else{t.done=1;(TALK[c.id]=TALK[c.id]||[]).push(['ai','just now',t.end]);redraw(c);if(cur===c.id&&!pan.contains(document.activeElement))panel();toast((c.t||'Card')+': '+t.end)}}if(!t.done){const r=c.el.querySelector('.reading');if(r)r.innerHTML=bot+t.steps[t.at]}}});badge();if(!live)clearInterval(tick)},1000)}
function badge(){const live=tasks.filter(t=>!t.done&&!t.queued).length,s=all.filter(c=>c.s==='sug').length;$('#aib').innerHTML=!connected?ic('bot',16)+'AI not connected':live?`<span class="dotp"></span>AI, ${live}<span class="lg"> working</span>`:ic('bot',16)+(s?`AI, ${s}<span class="lg"> suggestion${s>1?'s':''}</span>`:'AI');if(!$('#ai').hidden)tray()}
function tray(){const s=all.filter(c=>c.s==='sug'),live=tasks.filter(t=>!t.done),done=tasks.filter(t=>t.done);
  const h=t=>`<div class="task"><div class="h"><button class="nm" data-go="${t.id}">${esc(t.name)}</button><span class="sub n">${t.queued?'waiting':t.t+' s'}</span></div>${t.queued?'':`<ol>${t.steps.map((x,i)=>i>t.at?'':`<li class="${i===t.at?'now':''}">${i===t.at?ic('eye',14):ic('check',14)}${esc(x)}</li>`).join('')}</ol><button class="b" data-stop="${tasks.indexOf(t)}" style="margin-top:var(--space-8);min-height:var(--control-s)">Stop</button>`}</div>`;
  const el=$('#ai'),y=el.scrollTop;el.innerHTML=`<div class="top"><h2>${connected?'Claude is connected':'No AI connected'}</h2><button class="ic" data-x="close" aria-label="Close">${ic('x',18)}</button></div><p class="sub" style="margin:var(--space-2) 0 var(--space-12)">${connected?'Through MCP, with your account. It can suggest, never decide.':'Everything still works. What you ask waits in line until one connects.'}</p>
  ${live.map(h).join('')||'<div class="task sub">Nothing running.</div>'}
  <h3>${s.length?s.length+(s.length>1?' suggestions':' suggestion')+' to review':'No suggestions left'}</h3>${s.length?`<button class="b m" data-x="review" style="width:100%;min-height:var(--control-l)">Review them one by one</button>`:''}
  ${done.length?`<h3>Finished</h3>${done.slice(0,4).map(t=>`<div class="task" style="padding:var(--space-8) 0"><button class="nm" data-go="${t.id}">${esc(byId[t.id].t||'Card')}</button><div class="sub">${esc(t.end)}</div></div>`).join('')}`:''}
  <div style="margin-top:var(--space-16)"><button class="b" data-x="con">${connected?'See it without an AI':'Connect Claude again'}</button></div>`;el.scrollTop=y}
$('#aib').onclick=()=>{const a=$('#ai');a.hidden=!a.hidden;if(!a.hidden){stopReview();closeCard();$('#dif').hidden=true;tray()}};
$('#ai').onclick=e=>{const b=e.target.closest('button');if(!b)return;e.stopPropagation();const d=b.dataset;if(d.go)openCard(d.go);else if(d.stop!=null){const t=tasks.splice(+d.stop,1)[0];redraw(byId[t.id]);badge();toast('Stopped. Nothing was changed.')}
  else if(d.x==='close')$('#ai').hidden=true;else if(d.x==='review')review();else if(d.x==='con'){connected=!connected;tasks.forEach(t=>{if(!t.done)t.queued=!connected});all.filter(c=>(c.files||[]).some(f=>f.s==='ai')).forEach(c=>redraw(c));new Set(tasks.map(t=>t.id)).forEach(i=>redraw(byId[i]));badge();run()}};
// review: fly to each suggestion, decide, move on
let rq=null,ri=0;
function review(){rq=all.filter(c=>c.s==='sug');ri=0;if(!rq.length)return;$('#ai').hidden=true;closeCard();stepR()}
function stepR(){if(!rq)return;if(ri>=rq.length){const n=all.filter(c=>c.s==='sug').length;stopReview();fit();toast(n?`Done. ${n} left for later.`:'All reviewed.');return}
  const c=rq[ri];cur=c.id;filter();wires();const v=view(),z=v.w<700?.85:1;fly({z,x:v.w/2-(c.x+W/2)*z,y:v.h*.32-(c.y+c.hh/2)*z},650);
  const r=$('#rev');r.hidden=false;r.innerHTML=`<div class="h"><b>${NAME[c.h]}: ${esc(c.t)}</b><span class="sub n">${ri+1} of ${rq.length}</span></div><p>${esc(c.why)}</p><div class="row"><button class="b m" data-r="1">Accept <kbd>A</kbd></button><button class="b" data-r="0">Deny <kbd>D</kbd></button><button class="b" data-r="2">Later <kbd>S</kbd></button><button class="b" data-r="3">Open card</button><button class="ic" data-r="4" aria-label="Stop reviewing" style="margin-left:auto">${ic('x',18)}</button></div>`}
function stopReview(){if(!rq)return;rq=null;cur=null;$('#rev').hidden=true;filter();wires()}
function decide(c,ok){const o=c.s;change(c,ok?{s:'open'}:{s:'out'},ok?'Accepted. It is on the board as an open '+(c.h==='rec'?'recommendation':'idea')+'.':'Denied. The AI won\'t suggest it again.',ok?'You accepted the suggestion':'You denied the suggestion');badge()}
const rv=k=>{const c=rq[ri];if(k===4)return stopReview();if(k===3){return openCard(c.id)}if(k<2)decide(c,k);ri++;setTimeout(stepR,k<2&&!calm?650:0)};
$('#rev').onclick=e=>{const b=e.target.closest('button');if(b)rv(+b.dataset.r)};
addEventListener('keydown',e=>{if($('#full').hidden||e.target.matches('input,textarea,select,[contenteditable]')||e.ctrlKey||e.metaKey)return;const k={a:1,d:0,s:2}[e.key.toLowerCase()];if(rq&&k!=null&&!$('#rev').hidden){e.preventDefault();rv(k)}else if(e.key==='Escape'){if(rq)stopReview();else if(cur)closeCard();else $('#ai').hidden=true}});
$('#wr').onclick=()=>goScene(10);

let ready=false,scene=0;
new ResizeObserver(()=>{if(ready&&!$('#full').hidden&&!cur&&level==='far')fit(0);else if(ready&&WW)paint()}).observe(port);
document.fonts.ready.then(()=>{if(ready&&!$('#full').hidden){const c=cur;layout();if(c)toCard(byId[c],0);else if(scene)start(scene,0);filter()}});
function start(s,ms){scene=s;Edit.leave(s);if(s>7){closeCard();stopReview();$('#ai').hidden=true;Edit.start(s,ms);return}if(s===4){closeCard();stopReview();$('#ai').hidden=true;fit(ms)}
  if(s===5)openCard('a6');
  if(s===6){closeCard();stopReview();if(!tasks.some(t=>!t.done)){tasks.unshift({...mk('b3','Recheck: Search nodes short on CPU',['Reading CPU, busiest node','Reading CPU by node','Comparing Average 2 with Stress','Looking for anything against it'],'Still holds, and it now has a better question: why do two nodes get most of the work?')},{...mk('e4','Sort 6 new files from the endurance run',['Reading heap-04h.png','Reading heap-08h.png','Lining up the clocks','Matching them to cards'],'Matched 2 files to this card. 4 had nothing to do with it.')});['b3','e4'].forEach(i=>redraw(byId[i]));run()}badge();$('#ai').hidden=false;tray();
    const a=byId.b3,v=view();if(v.w<700)toCard(a,ms);else{const g=CASES[a.g];fly({z:.86,x:30-g.x*.86,y:20-g.y*.86},ms)}}}
return{
  show(s,sameTheme){$('#full').hidden=false;const first=!ready;if(first||!sameTheme){render();ready=true;tasks.forEach(t=>redraw(byId[t.id]))}filter();badge();if(first||s!==scene)start(s,first?0:600);else{if(cur){panel();toCard(byId[cur],0)}wires();paint()}filter()},
  hide(){$('#full').hidden=true;Fan.close(true)},
  // what edit.js needs to change the board
  api:{byId,all,links,ic,esc,draw,plate,num,word,NAME,near,port,world,W,fly,fit,toCard,redraw,filter,wires,heads,badge,toast,openCard,closeCard,recheck,runsBar,view,change,pile,
    get cur(){return cur},get cam(){return cam},get level(){return level},get connected(){return connected},get scene(){return scene},
    task(id,name,steps,end,cb,pace){tasks.unshift({...mk(id,name,steps,end),cb,pace,queued:!connected});redraw(byId[id]);badge();run()},
    unpanel:()=>cur&&!pan.hidden&&panel(),tidyB,
    mark(id){cur=id;pan.hidden=true;filter();wires()},
    screen(c){const r=port.getBoundingClientRect();return{x:r.left+cam.x+c.X*cam.z,y:r.top+cam.y+c.Y*cam.z,w:W*c.S*cam.z,h:c.hh*c.S*cam.z}},
    add(c){c.vis=c.vis||'Internal';Object.assign(c,{x:0,y:0,X:0,Y:0,S:1,hh:120,lh:0});byId[c.id]=c;all.push(c);const e=document.createElement('article');e.className='c '+c.h+' '+(c.s||'');e.dataset.id=c.id;e.tabIndex=0;e.style.setProperty('--r',((seed(c.id)()-.5)*2.2).toFixed(2)+'deg');e.innerHTML=inner(c);world.insertBefore(e,$('#over'));c.el=e},
    groups(){world.querySelectorAll('.grp').forEach(e=>e.remove());CASES.forEach((g,i)=>{const b=document.createElement('button');b.className='grp';b.dataset.g=i;world.insertBefore(b,world.querySelector('.c'))})},
    // arrange again, and keep one card still on the screen while the rest makes room
    relay(id){const c=id&&byId[id],o=c&&c.X!=null?[c.X,c.Y]:null;world.classList.add('flow');layout();if(o){cam.x-=(c.X-o[0])*cam.z;cam.y-=(c.Y-o[1])*cam.z}world.classList.add('flow');level='';paint();world.classList.add('flow');filter();setTimeout(()=>world.classList.remove('flow'),450)}}
}})();
