// Ray-marched ASCII objects for <pre class="asc" data-shape="raised|model|crew|torus|device" data-rows="N">; the no-WebGL fallback.
(()=>{
const RM=matchMedia('(prefers-reduced-motion: reduce)');
const RAMP=' .,:;-=+*x#%@';
const box=(x,y,z,b,r)=>{const qx=Math.abs(x)-b+r,qy=Math.abs(y)-b+r,qz=Math.abs(z)-b+r;return Math.hypot(Math.max(qx,0),Math.max(qy,0),Math.max(qz,0))+Math.min(Math.max(qx,qy,qz),0)-r};
const SH={
raised:(x,y,z)=>{const a=box(x+.17,y+.17,z+.17,.5,.03),b=box(x-.51,y-.51,z-.51,.17,.02);return a<b?[a,0]:[b,1]},
model:(x,y,z)=>{const a=Math.hypot(x,y,z)-.6,c=Math.cos(.45),s=Math.sin(.45),u=x*c+y*s,v=-x*s+y*c,b=Math.hypot(Math.hypot(u,z)-.9,v)-.05;return a<b?[a,0]:[b,1]},
device:(x,y,z)=>{const qx=Math.abs(x)-.3,qy=Math.abs(y)-.72,d2=Math.hypot(Math.max(qx,0),Math.max(qy,0))+Math.min(Math.max(qx,qy),0)-.14,dz=Math.abs(z)-.05,a=Math.min(Math.max(d2,dz),0)+Math.hypot(Math.max(d2,0),Math.max(dz,0))-.01,b=box(x,y-.7,z-.07,.1,.02);return a<b?[a,0]:[b,1]},
torus:(x,y,z)=>{const q=Math.hypot(Math.hypot(x,z)-.62,y)-.27;return[q,y>.18?1:0]},
crew:(x,y,z)=>{const a=Math.hypot(x,y-.42,z)-.3,b=Math.hypot(x+.46,y+.36,z)-.3,c=Math.hypot(x-.46,y+.36,z)-.3,m=Math.min(a,c);return b<m?[b,1]:[m,0]}
};
const L=[-.45,.62,.64],ln=Math.hypot(...L);L[0]/=ln;L[1]/=ln;L[2]/=ln;
const draw=(el,t)=>{const f=SH[el.dataset.shape]||SH.raised,rows=+el.dataset.rows||24,cols=Math.round(rows*2.2),zoom=+el.dataset.z||1.05;
const ay=t/2600,ax=.42,cy=Math.cos(ay),sy=Math.sin(ay),cx=Math.cos(ax),sx=Math.sin(ax);
const rot=(x,y,z)=>{const y1=y*cx-z*sx,z1=y*sx+z*cx;return[x*cy+z1*sy,y1,-x*sy+z1*cy]};
const sd=(x,y,z)=>{const p=rot(x,y,z);return f(p[0],p[1],p[2])};
let out='';
for(let r=0;r<rows;r++){let line='';for(let c=0;c<cols;c++){
const px=((c+.5)/cols*2-1)*zoom*cols/rows*.59,py=-((r+.5)/rows*2-1)*zoom;let z=-2.2,hit=null;
for(let i=0;i<48;i++){const d=sd(px,py,z);if(d[0]<.004){hit=d;break}z+=d[0];if(z>2.2)break}
if(!hit){line+=' ';continue}
const e=.003,n=[sd(px+e,py,z)[0]-sd(px-e,py,z)[0],sd(px,py+e,z)[0]-sd(px,py-e,z)[0],sd(px,py,z+e)[0]-sd(px,py,z-e)[0]],nl=Math.hypot(...n)||1;
const lum=Math.max(0,(n[0]*L[0]+n[1]*L[1]-n[2]*L[2])/nl)*.85+.12,k=Math.min(RAMP.length-1,Math.max(1,Math.round(lum*(RAMP.length-1)))),ch=RAMP[k];
line+=hit[1]?`<b>${ch}</b>`:k<4?`<i>${ch}</i>`:ch}
out+=line+'\n'}
el.innerHTML=out};
const els=[...document.querySelectorAll('pre.asc')];const vis=new Set();
const io=new IntersectionObserver(es=>es.forEach(e=>e.isIntersecting?vis.add(e.target):vis.delete(e.target)));
els.forEach(el=>{draw(el,1500);io.observe(el)});
let last=0;const loop=t=>{if(!RM.matches&&t-last>60){last=t;vis.forEach(el=>draw(el,t))}requestAnimationFrame(loop)};requestAnimationFrame(loop);
})();
