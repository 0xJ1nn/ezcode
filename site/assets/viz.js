// Live 3D objects for the landing page: <canvas data-viz data-modes="..." data-shapes="..."> in a .viz box.
// Render styles: ascii, halftone, particles, cube (LED cube). Needs three.js r128; without WebGL the ASCII fallback stays.
(()=>{
const RM=matchMedia('(prefers-reduced-motion: reduce)');
const H3=Math.hypot;
const sdBox=(x,y,z,bx,by,bz,r)=>{const qx=Math.abs(x)-bx+r,qy=Math.abs(y)-by+r,qz=Math.abs(z)-bz+r;return H3(Math.max(qx,0),Math.max(qy,0),Math.max(qz,0))+Math.min(Math.max(qx,Math.max(qy,qz)),0)-r};
const sdSph=(x,y,z,r)=>H3(x,y,z)-r;
const sdTor=(x,y,z,R,r)=>H3(H3(x,z)-R,y)-r;
const RC=Math.cos(.45),RS=Math.sin(.45);
let BAND=0;
const mkModel=tube=>(x,y,z)=>{const a=sdSph(x,y,z,.6),b=sdTor(x*RC+y*RS,-x*RS+y*RC,z,.9,tube);return a<b?[a,0]:[b,1,1]};
const SH={
raised:(x,y,z)=>{const a=sdBox(x+.17,y+.17,z+.17,.5,.5,.5,.03),b=sdBox(x-.51,y-.51,z-.51,.17,.17,.17,.02);return a<b?[a,0]:[b,1]},
model:mkModel(.035),
agents:(x,y,z)=>{const a=sdSph(x,y-.42,z,.3),b=sdSph(x+.46,y+.36,z,.3),c=sdSph(x-.46,y+.36,z,.3),m=Math.min(a,c);return b<m?[b,1]:[m,0]},
device:(x,y,z)=>{const qx=Math.abs(x)-.44+.14,qy=Math.abs(y)-.86+.14,d2=H3(Math.max(qx,0),Math.max(qy,0))+Math.min(Math.max(qx,qy),0)-.14,dz=Math.abs(z)-.05;
const a=Math.min(Math.max(d2,dz),0)+H3(Math.max(d2,0),Math.max(dz,0))-.01,b=sdBox(x,y-.7,z-.06,.12,.035,.015,.015);return a<b?[a,0]:[b,1]},
torus:(x,y,z)=>[sdTor(x,y,z,.6,.27),0],
sphere:(x,y,z)=>[sdSph(x,y,z,.72),0],
scan:(x,y,z)=>[sdSph(x,y,z,.72),Math.abs(y-BAND)<.09?1:0]
};

/* lattice shell: grid points that sit on a shape's surface */
const shell=(k,s)=>{const f=SH[k],P=[],L=1.02;for(let x=-L;x<=L;x+=s)for(let y=-L;y<=L;y+=s)for(let z=-L;z<=L;z+=s){const r=f(x,y,z);if(Math.abs(r[0])<s*.5||(r[2]&&r[0]<0))P.push([x,y,z,r[1]?1:0])}return P};
const adaptShell=(k,n)=>{const a=shell(k,.08);return shell(k,.08*Math.sqrt(a.length/n))};
const fitN=(P,N)=>{const out=[];if(P.length>=N){const st=P.length/N;for(let i=0;i<N;i++)out.push(P[Math.floor(i*st)])}else{for(let i=0;i<N;i++)out.push(P[i%P.length])}return out.sort((a,b)=>b[1]-a[1]||a[0]-b[0])};
const ease=e=>e<.5?4*e*e*e:1-(-2*e+2)**3/2;
const initViz=(cv,opts)=>{
const KEYS=opts.shapes;let mode=opts.modes[0];
if(!window.THREE)return null;
const T=THREE;let R;
try{R=new T.WebGLRenderer({canvas:cv,antialias:true,alpha:true})}catch(e){return null}
const pr=Math.min(devicePixelRatio||1,2);R.setPixelRatio(pr);R.setClearColor(0,0);
const cam=new T.PerspectiveCamera(30,1,.1,60);cam.position.set(0,0,5.4);
const col={ink:new T.Color(),acc:new T.Color(),dim:new T.Color()};
const SS=1.2;let W=1,Hh=1;

/* particles */
const N=opts.modes.includes('particles')?(opts.points||6000):1;
const shapes=KEYS.map(k=>N>1?fitN(adaptShell(k,N),N).map(p=>[p[0]*SS,p[1]*SS,p[2]*SS,p[3]]):[[0,0,0,0]]);
const pos=new Float32Array(N*3),from=new Float32Array(N*3),spk=new Float32Array(N),aC=new Float32Array(N),dl=new Float32Array(N);
for(let i=0;i<N;i++){pos.set(shapes[0][i].slice(0,3),i*3);spk[i]=Math.random()<.035?1:0;aC[i]=shapes[0][i][3]}
const pg=new T.BufferGeometry();pg.setAttribute('position',new T.BufferAttribute(pos,3));pg.setAttribute('aS',new T.BufferAttribute(spk,1));pg.setAttribute('aC',new T.BufferAttribute(aC,1));
const pm=new T.ShaderMaterial({transparent:true,depthWrite:false,uniforms:{uSize:{value:2.4},uPR:{value:pr},uMouse:{value:new T.Vector2(9,9)},uAsp:{value:1},uInk:{value:new T.Color()},uAcc:{value:new T.Color()},uOp:{value:1}},
vertexShader:`uniform float uSize,uPR,uAsp;uniform vec2 uMouse;attribute float aS;attribute float aC;varying float vA;varying float vM;
void main(){vec4 mv=modelViewMatrix*vec4(position,1.);vec4 cp=projectionMatrix*mv;vec2 nd=cp.xy/cp.w;vec2 d=nd-uMouse;d.x*=uAsp;float l=length(d);
if(l<.28){vec2 pu=normalize(d+1e-5)*(.28-l)*.45;pu.x/=uAsp;nd+=pu;}cp.xy=nd*cp.w;gl_Position=cp;
gl_PointSize=uSize*uPR*(5.4/-mv.z);vA=clamp(1.-(-mv.z-4.6)*.75,.18,1.);vA=max(vA,aC*.9);vM=max(aC,aS*.8);}`,
fragmentShader:`uniform vec3 uInk,uAcc;uniform float uOp;varying float vA;varying float vM;
void main(){vec2 c=gl_PointCoord-.5;float d=length(c);if(d>.5)discard;float a=smoothstep(.5,.34,d);gl_FragColor=vec4(mix(uInk,uAcc,vM),a*vA*uOp);}`});
const pScene=new T.Scene(),pGrp=new T.Group();pGrp.add(new T.Points(pg,pm));pScene.add(pGrp);
let mT=-1,mTo=0;const MD=1700;
const morphTo=s=>{if(s===mTo&&mT<0)return;for(let i=0;i<N*3;i++)from[i]=pos[i];mTo=s;mT=performance.now();if(RM.matches)mT-=MD*2;
for(let i=0;i<N;i++){dl[i]=(1-(from[i*3+1]+1.3)/2.6)*.4+Math.random()*.08;aC[i]=shapes[s][i][3]}pg.attributes.aC.needsUpdate=true;sw={t0:performance.now()-(RM.matches?9e3:0),to:s};kick()};

/* solids for halftone and ASCII */
const hScene=new T.Scene(),hGrp=new T.Group();hScene.add(hGrp);
hScene.add(new T.AmbientLight(0xffffff,.2));const k1=new T.DirectionalLight(0xffffff,.95);k1.position.set(-1.5,3,2.6);hScene.add(k1);
const k2=new T.DirectionalLight(0xffffff,.5);k2.position.set(3.5,-.6,2);hScene.add(k2);
const Wm=new T.MeshStandardMaterial({color:0xffffff,roughness:.35,metalness:0}),Bm=new T.MeshStandardMaterial({color:0x0000ff,emissive:0x000070,roughness:.4,metalness:0}),Dm=new T.MeshStandardMaterial({color:0x2a2a2a,roughness:.3});
const ms=(g,m,x=0,y=0,z=0)=>{const o=new T.Mesh(g,m);o.position.set(x,y,z);return o};
const MK={
raised:g=>g.add(ms(new T.BoxGeometry(1,1,1),Wm,-.17,-.17,-.17),ms(new T.BoxGeometry(.34,.34,.34),Bm,.51,.51,.51)),
model:g=>{g.add(ms(new T.SphereGeometry(.6,64,48),Wm));const rp=new T.Group();rp.rotation.z=.45;const ring=ms(new T.TorusGeometry(.9,.035,16,220),Bm);ring.rotation.x=Math.PI/2;rp.add(ring);g.add(rp)},
agents:g=>g.add(ms(new T.SphereGeometry(.3,48,32),Wm,0,.42,0),ms(new T.SphereGeometry(.3,48,32),Wm,-.46,-.36,0),ms(new T.SphereGeometry(.3,48,32),Bm,.46,-.36,0)),
torus:g=>{const o=ms(new T.TorusGeometry(.6,.27,48,160),Wm);o.rotation.x=.35;g.add(o)},
device:g=>{const s=new T.Shape(),w=.44,h=.86,r=.14;s.moveTo(-w+r,-h);s.lineTo(w-r,-h);s.quadraticCurveTo(w,-h,w,-h+r);s.lineTo(w,h-r);s.quadraticCurveTo(w,h,w-r,h);s.lineTo(-w+r,h);s.quadraticCurveTo(-w,h,-w,h-r);s.lineTo(-w,-h+r);s.quadraticCurveTo(-w,-h,-w+r,-h);
const x=new T.ExtrudeGeometry(s,{depth:.08,bevelEnabled:true,bevelThickness:.02,bevelSize:.02,bevelSegments:3,curveSegments:16});x.center();
g.add(ms(x,Wm),ms(new T.BoxGeometry(.74,1.5,.01),Dm,0,-.03,.066),ms(new T.BoxGeometry(.24,.07,.03),Bm,0,.7,.07))}
};
const G=KEYS.map(k=>{const g=new T.Group();if(MK[k])MK[k](g);return g});
G.forEach((g,i)=>{g.visible=i===0;hGrp.add(g)});
let sw={t0:-9e3,to:0},shown=0;
const rt=new T.WebGLRenderTarget(2,2);
const qScene=new T.Scene(),qCam=new T.OrthographicCamera(-1,1,1,-1,0,1);
const qm=new T.ShaderMaterial({depthTest:false,blending:T.NoBlending,uniforms:{tD:{value:rt.texture},uCell:{value:10},uRes:{value:new T.Vector2(1,1)},uInk:{value:new T.Color()},uAcc:{value:new T.Color()},uDim:{value:new T.Color()},uT:{value:0}},
vertexShader:`void main(){gl_Position=vec4(position.xy,0.,1.);}`,
fragmentShader:`uniform sampler2D tD;uniform vec2 uRes;uniform float uCell,uT;uniform vec3 uInk,uAcc,uDim;
vec4 S(vec2 p){return texture2D(tD,p/uRes);}float A(vec4 s){return smoothstep(.25,.6,s.b-max(s.r,s.g));}
float C(vec2 c,float z){vec2 o=vec2(z*.3);return(S(c).a+S(c+o).a+S(c-o).a+S(c+vec2(o.x,-o.y)).a+S(c+vec2(-o.x,o.y)).a)/5.;}
void main(){vec2 fc=gl_FragCoord.xy;vec2 cell=floor(fc/uCell);vec2 ctr=(cell+.5)*uCell;float q=uCell*.25;
float mx=max(max(A(S(ctr+vec2(q,q))),A(S(ctr-vec2(q,q)))),max(A(S(ctr+vec2(q,-q))),A(S(ctr+vec2(-q,q)))));
float z=uCell;vec2 cc=ctr;if(mx>.2){z=uCell*.5;cc=(floor(fc/z)+.5)*z;}
vec4 s=S(cc);float ac=A(s);float cv=C(cc,z);float lum=dot(s.rgb,vec3(.3,.59,.11));
float r=s.a>.02?sqrt(clamp(max(lum,ac*.9)*1.15,0.,1.))*.47*(.35+.65*cv):0.;float d=length(fc-cc)/z;float d0=length(fc-ctr)/uCell;
float sc=sin(cell.y*.35-uT*2.)*.5+.5;float bg=mx>.2?0.:smoothstep(.13,.08,d0)*(.55+.45*sc);float dt=smoothstep(r,r-.07,d)*step(.05,r);
vec3 c=mix(uDim,mix(uInk,uAcc,ac),dt);float a=max(bg,dt);gl_FragColor=vec4(c*a,a);}`});
const RAMP=' .,:;-=+*x#%@',NG=RAMP.length,atl=document.createElement('canvas');atl.width=NG*32;atl.height=56;
const atx=new T.CanvasTexture(atl);atx.minFilter=T.LinearFilter;atx.magFilter=T.LinearFilter;atx.generateMipmaps=false;
(()=>{const g=atl.getContext('2d');g.fillStyle='#fff';g.font='500 40px "Geist Mono",ui-monospace,monospace';g.textAlign='center';g.textBaseline='middle';for(let i=0;i<NG;i++)g.fillText(RAMP[i],i*32+16,30);atx.needsUpdate=true})();
const am=new T.ShaderMaterial({depthTest:false,blending:T.NoBlending,uniforms:{tD:{value:rt.texture},tG:{value:atx},uRes:{value:new T.Vector2(1,1)},uCell:{value:new T.Vector2(9,15)},uN:{value:NG},uInk:{value:new T.Color()},uAcc:{value:new T.Color()},uDim:{value:new T.Color()},uT:{value:0}},
vertexShader:`void main(){gl_Position=vec4(position.xy,0.,1.);}`,
fragmentShader:`uniform sampler2D tD,tG;uniform vec2 uRes,uCell;uniform float uN,uT;uniform vec3 uInk,uAcc,uDim;
vec4 S(vec2 p){return texture2D(tD,p/uRes);}float A(vec4 s){return smoothstep(.25,.6,s.b-max(s.r,s.g));}
void main(){vec2 fc=gl_FragCoord.xy;vec2 cell=floor(fc/uCell);vec2 ctr=(cell+.5)*uCell;vec2 q=uCell*.25;
float mx=max(max(A(S(ctr+q)),A(S(ctr-q))),max(A(S(ctr+vec2(q.x,-q.y))),A(S(ctr+vec2(-q.x,q.y)))));
vec2 z=uCell;vec2 cc=ctr;vec2 id=cell;
vec4 s=S(cc);vec2 o=z*.3;float cv=(s.a+S(cc+o).a+S(cc-o).a+S(cc+vec2(o.x,-o.y)).a+S(cc+vec2(-o.x,o.y)).a)/5.;
float lum=dot(s.rgb,vec3(.3,.59,.11));float ac=A(s);
vec2 bq=mod(id,2.);float by=mod(bq.x*2.+bq.y*3.,4.)/4.;float v=s.a>.05?clamp(pow(clamp(max(lum*.95,ac*.8),0.,1.),1.25)*(.3+.7*cv)+(by-.4)*.09,.04,1.):0.;vec2 f=fract(fc/z);float idx;vec3 col;float k;
float hs=fract(sin(dot(id+floor(uT*6.),vec2(12.9898,78.233)))*43758.5453);
if(v>.03){idx=min(uN-1.,1.+floor(v*(uN-1.)));if(hs>.985)idx=max(1.,idx-2.);col=mix(uInk,uAcc,ac);k=1.;}
else{float w=sin(cell.x*.23+cell.y*.17-uT*1.3)*.5+.5;idx=w>.92?2.:1.;col=uDim;k=.8;}
float g=texture2D(tG,vec2((idx+f.x)/uN,f.y)).a*k;gl_FragColor=vec4(col*g,g);}`});
const qMesh=new T.Mesh(new T.PlaneGeometry(2,2),qm);qScene.add(qMesh);

/* LED cube: a volume of lights; the object is drawn inside it */
const GN=15,SP=.105,cnt=GN*GN*GN;
const led=new T.InstancedMesh(new T.SphereGeometry(.028,10,8),new T.MeshBasicMaterial({color:0xffffff}),cnt);
const L=[],tc=new T.Color(),mtx=new T.Matrix4();let ii=0;
for(let z=0;z<GN;z++)for(let y=0;y<GN;y++)for(let x=0;x<GN;x++){const p=[(x-(GN-1)/2)*SP,(y-(GN-1)/2)*SP,(z-(GN-1)/2)*SP];L.push(p);mtx.makeTranslation(p[0],p[1],p[2]);led.setMatrixAt(ii,mtx);led.setColorAt(ii,tc.set(0));ii++}
const cScene=new T.Scene(),cGrp=new T.Group();cGrp.add(led);cScene.add(cGrp);
const cubeColors=(t,sc)=>{const st=RM.matches,a=st?.5:t*.0004,ca=Math.cos(a),sa=Math.sin(a),f=SH[KEYS[shown]],k=.74*Math.max(.05,sc);BAND=st?.2:Math.sin(t*.0011)*.62;
for(let i=0;i<cnt;i++){const p=L[i],x=(p[0]*ca-p[2]*sa)/k,z=(p[0]*sa+p[2]*ca)/k,y=p[1]/k;const r=f(x,y,z);
let s=.2;if(r[1]&&r[0]<.1){tc.copy(col.acc);s=1.05}else if(Math.abs(r[0])<.075){tc.copy(col.ink);s=.95}else{tc.copy(col.dim)}
mtx.makeScale(s,s,s);mtx.setPosition(p[0],p[1],p[2]);led.setMatrixAt(i,mtx);led.setColorAt(i,tc)}led.instanceColor.needsUpdate=true;led.instanceMatrix.needsUpdate=true};

/* drag, tilt and render loop */
let rotY=0,vy=0,drag=null,tilt={x:0,y:0},cur={x:0,y:0},t0=performance.now(),last=t0,raf=0,vis=true;
const kick=()=>{if(!raf){last=performance.now();raf=requestAnimationFrame(frame)}};
const resize=()=>{W=cv.clientWidth;Hh=cv.clientHeight;if(!W||!Hh)return;R.setSize(W,Hh,false);cam.aspect=W/Hh;cam.position.z=Math.max(5.4,4.2/cam.aspect);cam.updateProjectionMatrix();
const vhh=Math.tan(15*Math.PI/180)*cam.position.z,vhw=vhh*cam.aspect,s=Math.min(1,Math.min(vhh,vhw)*.8/SS);pGrp.scale.setScalar(s);hGrp.scale.setScalar(s*SS);cGrp.scale.setScalar(Math.min(1.25,Math.min(vhh,vhw)*.95/1.2));
pm.uniforms.uAsp.value=cam.aspect;pm.uniforms.uSize.value=Math.max(1.6,Math.min(2.6,Hh/240));
rt.setSize(Math.round(W*pr),Math.round(Hh*pr));qm.uniforms.uRes.value.set(W*pr,Hh*pr);am.uniforms.uRes.value.set(W*pr,Hh*pr);
qm.uniforms.uCell.value=Math.round((W<600?6:8)*pr);am.uniforms.uCell.value.set(Math.round((W<600?6:8)*pr),Math.round((W<600?10:13)*pr));kick()};
function frame(now){raf=0;const dt=Math.min(.05,(now-last)/1000);last=now;const t=now-t0,still=RM.matches;
if(!drag)vy+=((still?0:.22)-vy)*Math.min(1,dt*1.6);rotY+=vy*dt;
cur.x+=(tilt.x-cur.x)*Math.min(1,dt*4);cur.y+=(tilt.y-cur.y)*Math.min(1,dt*4);
let busy=false;
const sk=Math.min(1,(now-sw.t0)/700);let sc=1;if(sk<1){busy=true;if(sk<.5){sc=1-ease(sk*2)}else{shown=sw.to;sc=ease((sk-.5)*2)}}else shown=sw.to;
if(mode==='particles'){
if(mT>=0){const k=(now-mT)/MD,tg=shapes[mTo];for(let i=0;i<N;i++){const e=ease(Math.min(1,Math.max(0,(k-dl[i])/.55))),o=i*3,q=tg[i];pos[o]=from[o]+(q[0]-from[o])*e;pos[o+1]=from[o+1]+(q[1]-from[o+1])*e;pos[o+2]=from[o+2]+(q[2]-from[o+2])*e}
pg.attributes.position.needsUpdate=true;if(k>1.1)mT=-1;busy=true}
pGrp.rotation.set(cur.x*.4+.42,rotY-.6+cur.y*.5,0);pGrp.position.y=still?0:Math.sin(t/900)*.04;R.setRenderTarget(null);R.setClearColor(0,0);R.clear();R.render(pScene,cam)}
else if(mode==='halftone'||mode==='ascii'){G.forEach((g,i)=>{g.visible=i===shown;g.scale.setScalar(Math.max(.001,sc))});
hGrp.rotation.set(cur.x*.4+.42,rotY-.6+cur.y*.5,0);qMesh.material=mode==='ascii'?am:qm;qm.uniforms.uT.value=am.uniforms.uT.value=still?0:t/1000;
R.setRenderTarget(rt);R.setClearColor(0,0);R.clear();R.render(hScene,cam);R.setRenderTarget(null);R.clear();R.render(qScene,qCam)}
else{cGrp.rotation.set(cur.x*.4+.3,rotY*.3+cur.y*.5-.5,0);cubeColors(t,sc);R.setRenderTarget(null);R.setClearColor(0,0);R.clear();R.render(cScene,cam)}
const moving=!still||busy||drag||Math.abs(vy)>.002||Math.abs(tilt.x-cur.x)>.001||Math.abs(tilt.y-cur.y)>.001;
if(vis&&moving)raf=requestAnimationFrame(frame)}
const ndc=e=>{const b=cv.getBoundingClientRect();return[((e.clientX-b.left)/b.width)*2-1,-(((e.clientY-b.top)/b.height)*2-1)]};
cv.addEventListener('pointerdown',e=>{drag={x:e.clientX,t:performance.now()};vy=0;try{cv.setPointerCapture(e.pointerId)}catch(_){}kick()});
cv.addEventListener('pointermove',e=>{const n=ndc(e);tilt={x:-n[1]*.5,y:n[0]*.5};pm.uniforms.uMouse.value.set(n[0],n[1]);
if(drag){const now=performance.now(),dx=e.clientX-drag.x,dtt=Math.max(1,now-drag.t)/1000;rotY+=dx*.012;vy=dx*.012/dtt*.6;drag={x:e.clientX,t:now}}kick()});
const end=()=>{drag=null;kick()};cv.addEventListener('pointerup',end);cv.addEventListener('pointercancel',end);
cv.addEventListener('pointerleave',()=>{tilt={x:0,y:0};pm.uniforms.uMouse.value.set(9,9);kick()});
const heroIO=new IntersectionObserver(e=>{vis=e[0].isIntersecting;if(vis)kick()});heroIO.observe(cv);
new ResizeObserver(resize).observe(cv);
RM.addEventListener('change',kick);
const setColors=()=>{const st=getComputedStyle(document.body),g=v=>st.getPropertyValue(v).trim();
col.ink.set(g('--ink'));col.acc.set(g('--acc'));col.dim.set(g('--dim'));const dark=true;
pm.uniforms.uInk.value.copy(col.ink);pm.uniforms.uAcc.value.copy(col.acc);pm.blending=dark?T.AdditiveBlending:T.NormalBlending;pm.uniforms.uOp.value=dark?.9:1;pm.needsUpdate=true;
for(const m of [qm,am]){m.uniforms.uInk.value.copy(col.ink);m.uniforms.uAcc.value.copy(col.acc);m.uniforms.uDim.value.copy(col.dim)}kick()};
resize();
return{setColors,kick,morphTo,setMode:m=>{mode=m;kick()}};
};

if(!window.THREE)return;
const fontsReady=document.fonts?document.fonts.ready:Promise.resolve();
const make=cv=>{const box=cv.closest('.viz'),modes=cv.dataset.modes.split(' '),shapes=cv.dataset.shapes.split(' ');
let v=null;try{v=initViz(cv,{modes,shapes,points:+cv.dataset.points||6000})}catch(e){v=null}
if(!v)return null;box.classList.add('live');const pre=box.querySelector('pre');if(pre)pre.remove();fontsReady.then(()=>v.setColors());return v};

const lazy=new IntersectionObserver(es=>es.forEach(e=>{if(e.isIntersecting){lazy.unobserve(e.target);make(e.target)}}),{rootMargin:'300px'});
document.querySelectorAll('canvas[data-viz]:not([data-hero])').forEach(cv=>lazy.observe(cv));

const hcv=document.querySelector('canvas[data-hero]');
const hero=hcv&&make(hcv);
if(!hero)return;
const lines=[...document.querySelectorAll('[data-claim]')],MODES=hcv.dataset.modes.split(' '),STEP=4600;
let ci=0,mi=Math.floor(Math.random()*MODES.length),timer=0;
const claim=(i,m)=>{const swap=()=>{ci=i;mi=m;hero.setMode(MODES[mi]);hero.morphTo(ci);hcv.style.opacity='1';
lines.forEach((l,k)=>l.setAttribute('aria-pressed',String(k===ci)))};
if(RM.matches){swap();return}hcv.style.opacity='0';setTimeout(swap,300)};
const next=()=>{clearTimeout(timer);if(RM.matches)return;timer=setTimeout(()=>{claim((ci+1)%lines.length,(mi+1+Math.floor(Math.random()*(MODES.length-1)))%MODES.length);next()},STEP)};
hero.setMode(MODES[mi]);lines.forEach((l,k)=>{l.setAttribute('aria-pressed',String(k===0));l.addEventListener('click',()=>{claim(k,(mi+1)%MODES.length);next()})});next();
document.addEventListener('visibilitychange',()=>{if(document.hidden)clearTimeout(timer);else next()});
})();
