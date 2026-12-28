// The fan: hover (or tap) a stack and it deals its cards out like a hand.
const Fan=(()=>{
  const calm=matchMedia('(prefers-reduced-motion:reduce)').matches;
  // a spring that overshoots once, written as an easing curve
  const spring=(()=>{const p=[];for(let i=0;i<=24;i++){const t=i/24;p.push((1-Math.exp(-6.2*t)*Math.cos(9.5*t)).toFixed(3))}p[24]=1;return CSS.supports('transition-timing-function','linear(0,1)')?'linear('+p.join(',')+')':'cubic-bezier(.2,1.3,.3,1)'})();
  let away=false,el=null,owner=null,openT,closeT,cards=[];
  function close(now){
    clearTimeout(openT);clearTimeout(closeT);if(!el){owner=null;return}
    const e=el,cs=cards,o=owner;if(e.contains(document.activeElement)){const h=o.closest('.c')||o;h.focus({preventScroll:true})}el=null;owner=null;cards=[];e.classList.remove('on');e.style.pointerEvents='none';
    if(now||calm||!o.isConnected){e.remove();return}
    cs.forEach((c,i)=>{c.style.pointerEvents='none';c.animate([{transform:c.rest,opacity:1},{transform:c.home,opacity:0}],{duration:190,easing:'cubic-bezier(.5,0,.8,.4)',fill:'forwards'})});
    setTimeout(()=>e.remove(),200);
  }
  function open(host,items,pick,bounds){
    if(owner===host)return;close(true);owner=host;away=false;
    const r=host.getBoundingClientRect(),vb=bounds||{left:0,top:0,right:innerWidth,bottom:innerHeight},phone=innerWidth<700;
    const W=phone?212:268,H=items[0].short?104:W*.68+14,n=items.length,R=760,room=Math.max(30,(vb.right-vb.left)/2-W/2-28);
    const half=n<2?0:Math.min(Math.min(15*(n-1),44)/2*Math.PI/180,Math.asin(Math.min(1,room/R))),step=n<2?0:half*2/(n-1)*180/Math.PI;
    const span=R*Math.sin(half)+W/2+14,drop=R*(1-Math.cos(half))+44;
    const x=Math.max(vb.left+span,Math.min(vb.right-span,r.left+r.width/2));
    const below=r.bottom+18+H+drop<vb.bottom,y=below?r.bottom+18:Math.max(vb.top+34,r.top-H-drop-4);
    el=document.createElement('div');el.id='fan';el.innerHTML='<div class="veil"></div>';el.dataset.look=document.body.dataset.look;
    cards=items.map((it,i)=>{
      const b=document.createElement('button');b.className='fp';b.innerHTML='<div class="in">'+it.html+'</div>';b.style.width=W+'px';b.style.left=x-W/2+'px';b.style.top=y+'px';b.style.transformOrigin='50% '+R+'px';
      const a=(i-(n-1)/2)*step;b.rest='rotate('+a+'deg)';b.home=`translate(${r.left+r.width/2-x}px,${r.top-y}px) scale(.8,.3) rotate(${(i%2?1:-1)*1.5}deg)`;
      const inn=b.firstChild;
      const lift=()=>cards.forEach((c,j)=>{const d=j-i,q=c.firstChild;if(!d){q.style.transform='translateY(-34px) scale(1.12)';c.style.zIndex=9}else{q.style.transform=`translateX(${Math.sign(d)*Math.max(0,34-Math.abs(d)*9)}px)`;c.style.zIndex=''}});
      const rest=()=>cards.forEach(c=>{c.firstChild.style.transform='';c.style.zIndex=''});
      b.onpointerenter=e=>{if(e.pointerType==='mouse')lift()};b.onpointerleave=e=>{if(e.pointerType==='mouse')rest()};b.onfocus=()=>{if(b.matches(':focus-visible'))lift()};
      if(pick&&!it.short)b.onclick=e=>{e.stopPropagation();close(true);pick(i)};
      el.append(b);b.style.transform=b.rest;
      if(!calm)b.animate([{transform:b.home,opacity:0},{opacity:1,offset:.18},{transform:b.rest,opacity:1}],{duration:620,delay:i*34,easing:spring,fill:'backwards'});
      return b});
    document.body.append(el);el.offsetWidth;el.classList.add('on');
    el.firstChild.onclick=()=>close();
  }
  // opts: sel, items(host), pick(host,i), bounds()
  function attach(root,o){
    const at=t=>t.closest&&t.closest(o.sel);
    root.addEventListener('pointerover',e=>{if(e.pointerType!=='mouse'||e.buttons)return;const d=at(e.target);clearTimeout(openT);
      if(d){if(d!==owner)openT=setTimeout(()=>open(d,o.items(d),i=>o.pick(d,i),o.bounds()),200)}});
    root.addEventListener('keydown',e=>{const d=at(e.target);if(d&&d===e.target&&(e.key==='Enter'||e.key===' ')){e.preventDefault();e.stopPropagation();open(d,o.items(d),i=>o.pick(d,i),o.bounds());cards[0].focus()}});
  }
  // leaving both the fan and its stack folds it back, wherever the mouse goes
  document.addEventListener('pointermove',e=>{if(!el||e.pointerType!=='mouse')return;const r=owner.getBoundingClientRect(),
    on=e.target.closest&&e.target.closest('.fp')||e.clientX>r.left-4&&e.clientX<r.right+4&&e.clientY>r.top-4&&e.clientY<r.bottom+26;
    if(on){clearTimeout(closeT);away=false}else if(!away){away=true;clearTimeout(closeT);closeT=setTimeout(close,240)}});
  addEventListener('keydown',e=>{if(e.key==='Escape'&&el){close();e.stopImmediatePropagation()}},true);
  return{open,close,attach,get isOpen(){return !!el}};
})();
