// Shaders for the space scene. SCENE draws sky, planet and ships; LENS shows the result in one of five materials.
export const HUES = { blue: "#5B8CFF", violet: "#A98BFF", rose: "#FF8FC7", coral: "#FF6B6B", amber: "#FFB547", mint: "#3DDC97", cyan: "#4FD8FF" };
const rgb = (hex) => [1, 3, 5].map((i) => ((parseInt(hex.slice(i, i + 2), 16) / 255) ** 2.2).toFixed(4)).join();
const PALETTE = Object.entries(HUES).map(([n, h]) => `const vec3 ${n}=vec3(${rgb(h)});`).join("");
const NOISE = `
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float hash3(vec3 p){p=fract(p*vec3(.1031,.1030,.0973));p+=dot(p,p.yxz+33.33);return fract((p.x+p.y)*p.z);}
float noise(vec3 p){vec3 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
 return mix(mix(mix(hash3(i),hash3(i+vec3(1,0,0)),f.x),mix(hash3(i+vec3(0,1,0)),hash3(i+vec3(1,1,0)),f.x),f.y),
 mix(mix(hash3(i+vec3(0,0,1)),hash3(i+vec3(1,0,1)),f.x),mix(hash3(i+vec3(0,1,1)),hash3(i+vec3(1,1,1)),f.x),f.y),f.z);}
float fbm(vec3 p){float a=.5,s=0.;for(int i=0;i<4;i++){s+=a*noise(p);p=p*2.03+17.1;a*=.5;}return s;}`;
export const QUAD = `#version 300 es
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0,1);}`;

export const SCENE = `#version 300 es
precision highp float;${PALETTE}${NOISE}
uniform float t,warp,cool;uniform vec2 size,mouse;uniform vec4 planet,craft[4],plume[4];uniform vec3 nose;layout(location=0) out vec4 o;layout(location=1) out vec4 metal;
const vec3 SUN=vec3(-.60,.74,-.06);
float smin(float a,float b,float k){float h=clamp(.5+.5*(b-a)/k,0.,1.);return mix(b,a,h)-k*h*(1.-h);}
float egg(vec3 p,vec3 r){float a=length(p/r);return a*(a-1.)/length(p/(r*r));}
float hull(vec3 p){
 p.z=abs(p.z);vec3 a=vec3(1.02,0,0),b=vec3(-.74,-.05,.98),q=p-a;float h=clamp(dot(q,b-a)/dot(b-a,b-a),0.,1.);
 q=p-mix(a,b,h);float w=(length(vec3(q.x,q.y*3.,q.z))-mix(.09,.25,sqrt(h))*(1.-.62*h*h*h))/3.;
 float d=smin(w,egg(p-vec3(.34,.03,0),vec3(.60,.115,.15)),.20);
 d=smin(d,egg(p-vec3(.50,.115,0),vec3(.26,.06,.075)),.05);
 return d+.004*sin(p.x*9.+t*1.3)*sin(p.z*8.-t);
}
vec3 streaks(vec2 uv){
 vec2 v=uv-vec2(.45,.12);float a=atan(v.y,v.x)/6.2832+.5,r=length(v);vec3 c=vec3(0);
 for(int i=0;i<3;i++){float n=130.+90.*float(i);float id=floor(a*n);float h=hash(vec2(id,float(i)*7.+1.)),h2=hash(vec2(id,float(i)*7.+4.));
  float z=fract(h-t*(.55+.6*h2));float at=.06/(z+.028);float len=at*(.35+.4*h2);float f=abs(fract(a*n)-.5)*2.;
  float s=smoothstep(at-len,at,r)*smoothstep(at+.02,at,r)*smoothstep(1.,.2,f);
  float p=fract(h2*7.3);vec3 k=p<.22?blue:p<.42?violet:p<.58?rose:p<.72?cyan:p<.84?amber:p<.92?mint:coral;
  c+=mix(k,vec3(1),.25)*s*step(.42,h)*smoothstep(.02,.35,r)*1.7;}
 return c+blue*.5*exp(-r*r*18.)+violet*.22*exp(-r*2.6);
}
vec3 tone(vec3 c){c=c*(2.51*c+.03)/(c*(2.43*c+.59)+.14);return pow(clamp(c,0.,1.),vec3(1./2.2));}
vec3 sky(vec3 d){
 float n=fbm(d*2.6+vec3(0,t*.006,2.)),m=fbm(d*4.4+n*2.2+9.);
 vec3 c=vec3(.0018,.002,.0045);
 c+=mix(blue,violet,smoothstep(.3,.7,m))*pow(smoothstep(.40,.86,n),1.6)*.36;
 c+=mix(rose,coral,m)*pow(smoothstep(.52,.86,m*n*2.),2.)*.16;
 for(int i=0;i<2;i++){float g=i==0?150.:70.;vec2 u=d.xy/abs(d.z)*g;vec2 id=floor(u);float h=hash(id+float(i)*31.);
  if(h>.982){vec2 f=fract(u)-.5-(vec2(hash(id+3.),hash(id+7.))-.5)*.6;float s=(h-.982)/.018;
   c+=mix(vec3(1),mix(cyan,amber,hash(id+1.)),.45)*exp(-dot(f,f)*(i==0?60.:90.))*s*(i==0?.9:2.4)*(.65+.35*sin(t*1.7+h*900.));}}
 return c;
}
vec3 studio(vec3 d){
 float w=d.y+.16*sin(d.x*3.1+t*.35)+.10*sin(d.z*4.3-t*.27);
 vec3 c=mix(vec3(.004,.005,.012),blue*.30,smoothstep(-.1,1.,w));
 c+=vec3(1.,.97,.94)*2.3*smoothstep(.20,.26,w)*smoothstep(.48,.40,w);
 c+=cyan*1.1*smoothstep(.66,.72,w)*smoothstep(.86,.78,w);
 c+=mix(rose,amber,smoothstep(-.6,.7,d.x))*1.5*smoothstep(-.10,-.28,w)*smoothstep(-1.,-.34,w);
 c+=violet*.7*smoothstep(-.5,-.85,w);
 return c;
}
vec3 world(vec3 n){
 float a=-.38;n.xy=mat2(cos(a),-sin(a),sin(a),cos(a))*n.xy;float s=t*.018;n.xz=mat2(cos(s),-sin(s),sin(s),cos(s))*n.xz;
 vec3 p=n*vec3(1.5,3.6,1.5);vec3 q=vec3(fbm(p+vec3(0,t*.012,0)),fbm(p+5.2),fbm(p+9.7));
 float f=fbm(p*.9+q*2.4),g=fbm(p*2.1+q*3.3+f*2.);
 float x=.5+.5*sin(n.y*6.5+q.x*6.+f*4.);
 vec3 deep=vec3(.035,.018,.16);
 vec3 c=mix(deep,violet*vec3(.62,.34,.95),smoothstep(.05,.42,x));
 c=mix(c,vec3(.95,.10,.36),smoothstep(.36,.66,x));c=mix(c,vec3(1.,.27,.10),smoothstep(.60,.84,x));c=mix(c,vec3(1.,.56,.12),smoothstep(.82,.98,x));
 c=mix(c,vec3(.02,.20,.75),smoothstep(.54,.68,q.y)*.8);
 vec3 k=mix(vec3(.01,.02,.10),blue*vec3(.5,.7,1.),smoothstep(.05,.42,x));
 k=mix(k,vec3(.02,.42,.80),smoothstep(.36,.66,x));k=mix(k,vec3(.03,.72,.52),smoothstep(.60,.84,x));k=mix(k,vec3(.70,1.,.85),smoothstep(.84,.99,x));
 k=mix(k,violet*.7,smoothstep(.54,.68,q.y)*.8);c=mix(c,k,cool);
 float vein=pow(1.-abs(g*2.-1.),9.);c+=mix(mix(rose,amber,f),mix(cyan,mint,f),cool)*vein*.30;
 return c*(.45+1.15*g);
}
void main(){
 vec2 uv=(gl_FragCoord.xy-.5*size)/size.y*2.;vec2 look=mouse*.035;
 vec3 ro=vec3(look*1.2,0),rd=normalize(vec3(uv-look*.5,-1.8));vec3 sun=normalize(SUN);
 vec3 c=vec3(0),C=planet.xyz;float R=planet.w;vec3 oc=ro-C;float b=dot(oc,rd),h=b*b-dot(oc,oc)+R*R,miss=sqrt(max(dot(oc,oc)-b*b,0.))/R;
 float side=dot(normalize(oc-b*rd),sun),tp=1e5;
 if(h<=0.){c=sky(rd)*(1.-.75*warp);if(warp>.01)c+=streaks(uv)*warp;
  c+=(blue*1.2+cyan*.45)*exp(-(miss-1.)*20.)*step(1.,miss)*smoothstep(-.35,.95,side)*1.15;
 }else{tp=-b-sqrt(h);vec3 n=normalize(ro+rd*tp-C);float l=dot(n,sun),day=smoothstep(-.12,.85,l);
  if(day>0.){float relief=fbm(n*vec3(5,9,5)+t*.02);vec3 m=normalize(n+.30*(relief-.47));
  float wet=pow(max(dot(reflect(rd,m),sun),0.),14.);
  c=world(n)*day*1.35+vec3(1.,.80,.66)*wet*.55*day;}
  float rim=pow(1.-max(dot(n,-rd),0.),3.);c+=(cyan*.7+blue*1.1)*rim*smoothstep(-.25,.7,l)*1.5+violet*rim*.10;}
 vec3 N=normalize(vec3(-.30,.90,.33));float tr=dot(C-ro,N)/dot(rd,N);
 if(tr>0.&&tr<tp){vec3 q=ro+rd*tr-C;float r=length(q)/R;if(r>1.28&&r<2.05){
  float k=(r-1.28)/.77,bands=(.35+.65*noise(vec3(r*46.,1,1)))*(.5+.5*noise(vec3(r*150.,3,1)));bands*=smoothstep(0.,.05,k)*smoothstep(1.,.86,k)*(1.-.9*smoothstep(.03,.015,abs(k-.56)));
  float sb=dot(q,sun),lit=(sb<0.&&length(q-sb*sun)<R)?.04:1.;
  vec3 rc=mix(vec3(1.,.42,.12),rose*vec3(1,.6,.9),smoothstep(0.,.5,k));rc=mix(rc,violet,smoothstep(.5,1.,k));rc=mix(rc,mix(mint,blue,k),cool);
  c=mix(c,rc*1.25*lit,clamp(bands*.95,0.,1.));}}
 metal=vec4(0);float near=1e5;
 for(int j=0;j<4;j++){float k=craft[j].w;if(k<=0.)continue;float J=float(j);
  vec3 f=normalize(nose+vec3(.05*sin(t*.5+J*2.),.04*sin(t*.61+J)+mouse.y*.05,.05*sin(t*.37+J*3.)));vec3 up=vec3(-.30+mouse.x*.12+.05*sin(t*.43+J*1.7),.62,.74);
  vec3 z=normalize(cross(f,up));mat3 M=mat3(f,cross(z,f),z);
  vec3 P=craft[j].xyz+vec3(.03*sin(t*.43+J*2.1),.035*sin(t*.7+J*1.3),0);
  vec3 lo=transpose(M)*(ro-P)/k,ld=transpose(M)*rd;
  for(int i=-1;i<2;i+=2){vec3 w=lo-vec3(-.16,0,.46*float(i));float A=dot(w,ld),B=ld.x,s=min((w.x-A*B)/(1.-B*B),0.);
   float u=max(dot(vec3(s,0,0)-w,ld),0.),dist=length(w+ld*u-vec3(s,0,0)),len=-s,wd=.040+.045*len+.010*sin(len*16.-t*14.);
   float g=exp(-dist*dist/(wd*wd))*exp(-len*plume[j].w)*(1.-exp(-len*18.));
   c+=mix(vec3(.80,.92,1.)*2.6,mix(plume[j].rgb,violet,smoothstep(.8,4.,len))*2.,smoothstep(0.,.6,len))*g*1.3;}
  float bb=dot(lo,ld),bh=bb*bb-dot(lo,lo)+1.9;if(bh<=0.)continue;
  float s=max(-bb-sqrt(bh),0.),end=-bb+sqrt(bh),px=1.5/(size.y*.9),best=1e5,bs=s;
  for(int i=0;i<80;i++){float d=hull(lo+ld*s);float cone=d*k/(s*k*px);if(cone<best){best=cone;bs=s;}if(d<.0008||s>end)break;s+=d*.75;}
  float cover=clamp(1.15-best,0.,1.);if(cover<=0.||bs*k>near)continue;near=bs*k;
  vec3 p=lo+ld*bs;vec2 e=vec2(.003,0);
  vec3 n=normalize(vec3(hull(p+e.xyy)-hull(p-e.xyy),hull(p+e.yxy)-hull(p-e.yxy),hull(p+e.yyx)-hull(p-e.yyx)));
  vec3 wn=normalize(M*(n+.05*vec3(sin(p.z*9.+t*.9),0,sin(p.x*8.-t*.7)))),r=reflect(rd,wn);
  float fr=pow(1.-max(dot(wn,-rd),0.),4.);
  vec3 m=studio(r)*vec3(.93,.96,1.)+fr*(blue*.8+rose*.35)+plume[j].rgb*.10+pow(max(dot(r,sun),0.),90.)*vec3(4.);
  float glass=smoothstep(.006,-.006,egg(p-vec3(.56,.145,0),vec3(.17,.05,.06)));m=mix(m,studio(r)*.30+cyan*.30+blue*.35,glass);
  metal=vec4(m,cover);}
 o=vec4(tone(c)*(1.-.22*dot(uv*vec2(.5,.8),uv*vec2(.5,.8))),1);metal.rgb=tone(metal.rgb);
}`;

export const LENS = `#version 300 es
precision highp float;${NOISE}
uniform sampler2D scene,glyphs,metal;uniform vec2 size,centre,fill,rim;uniform float dpr,t,wave,count,dim,shade;uniform int from,to;out vec4 o;
float lum(vec3 c){return dot(c,vec3(.3,.5,.2));}
vec4 at(vec2 px){return texture(scene,min(px/size*fill,rim));}
vec3 material(int m,vec2 px){
 if(m==4){vec3 c=at(px).rgb;return c+(hash(px+fract(t))-.5)*.022;}
 if(m==0){vec2 cell=vec2(7,12);vec2 id=floor(px/cell);vec3 c=at((id+.5)*cell).rgb;float l=pow(lum(c),.72);
  float g=floor(clamp(l*1.12,0.,.999)*count);vec2 f=fract(px/cell);f.y=1.-f.y;float ink=texture(glyphs,vec2((g+f.x)/count,f.y)).r;
  vec3 hue=c/max(max(c.r,max(c.g,c.b)),.02);return c*.20+hue*ink*(.35+.85*l);}
 if(m==1){float s=6.;mat2 r=mat2(.866,.5,-.5,.866);vec2 g=r*px/s;vec3 c=at((floor(g)+.5)*r*s).rgb;float l=pow(lum(c),.62);
  float d=smoothstep(.09,-.09,length(fract(g)-.5)-.62*sqrt(l));return min(c*1.35,1.)*d;}
 if(m==3){float s=7.;vec2 id=floor(px/s);vec3 c=at((id+.5)*s).rgb;vec2 f=abs(fract(px/s)-.5);float d=smoothstep(.40,.32,max(f.x,f.y));
  c*=smoothstep(.16,.52,max(c.r,max(c.g,c.b)));vec3 lv=floor(c*7.+.5)/7.;return lv*1.3*d+vec3(.018)*d+lv*.10;}
 vec3 sum=vec3(0);for(int k=0;k<2;k++){float s=k==0?2.6:4.2;vec2 id=floor(px/s);vec2 j=vec2(hash(id+float(k)*9.),hash(id+4.+float(k)));
  vec3 c=at((id+j)*s).rgb;float l=pow(max(c.r,max(c.g,c.b)),1.25);float on=step(hash(id+13.+float(k)*3.),l*1.05);
  float d=smoothstep(.62,.25,length(fract(px/s)-mix(vec2(.3),vec2(.7),j))*(k==0?1.25:1.7));sum+=c/max(max(c.r,max(c.g,c.b)),.3)*on*d*.9;}
 return sum;
}
void main(){
 vec2 px=gl_FragCoord.xy/dpr;vec4 raw=at(px),ship=texture(metal,min(px/size*fill,rim));
 vec3 c=material(to,px);
 if(from!=to){float far=length(px-centre)-wave;c=mix(material(from,px),c,smoothstep(14.,-14.,far));
  float ring=exp(-far*far/1600.)*step(1.,wave);c+=raw.rgb*ring*.9+vec3(.10,.16,.34)*ring;}
 c=mix(c,ship.rgb,ship.a);
 vec2 u=px/size;float side=shade<0.?1.-u.x:u.x,text=size.x>size.y*1.05?smoothstep(.72,.18,side):smoothstep(.62,.36,u.y);
 o=vec4(c*dim*(1.-abs(shade)*text),1);
}`;
