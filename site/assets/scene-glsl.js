// The shaders of the page's object. Look values come from the brand's halftone, particle and LED renderers.

const HEAD = `#version 300 es
precision highp float;
precision highp int;
`;

/** The brand's forms as distance fields: x is the distance, y is 1 on the lit part and 3 on a dark one. */
const FORMS = `
float box(vec3 p,vec3 b,float r){vec3 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,max(q.y,q.z)),0.)-r;}
float tor(vec3 p,float R,float r){return length(vec2(length(p.xz)-R,p.y))-r;}
vec2 un(vec2 a,vec2 b){return a.x<b.x?a:b;}
vec2 form(int f,vec3 p){
 if(f==0)return un(vec2(box(p+.17,vec3(.5),.03),0.),vec2(box(p-.51,vec3(.17),.02),1.));
 if(f==1){float b=length(p-vec3(.46,-.36,0.))-.3;float m=min(length(p-vec3(0.,.42,0.)),length(p-vec3(-.46,-.36,0.)))-.3;return un(vec2(m,0.),vec2(b,1.));}
 if(f==2){vec2 q=abs(p.xy)-vec2(.44,.86)+.14;float d=length(max(q,0.))+min(max(q.x,q.y),0.)-.14,z=abs(p.z)-.05;
  float s=min(max(d,z),0.)+length(max(vec2(d,z),0.))-.01;bool dark=p.z>.03&&abs(p.x)<.37&&abs(p.y+.03)<.75;
  return un(vec2(s,dark?3.:0.),vec2(box(p-vec3(0.,.7,.06),vec3(.12,.035,.015),.015),1.));}
 if(f==3)return vec2(tor(p,.6,.27),0.);
 float c=.9004471,s=.4349655;vec3 q=vec3(p.x*c+p.y*s,-p.x*s+p.y*c,p.z);
 return un(vec2(length(p)-.6,0.),vec2(tor(q,.9,.035),1.));
}`;

export const FULL_VS = `${HEAD}
void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(p*2.-1.,0.,1.);}`;

/** Lights the solid once per half cell; the halftone dots read their size from it. */
export const LIGHT_FS = `${HEAD}
out vec4 O;
uniform vec2 uGrid;uniform float uAspect;uniform mat3 uR;uniform vec4 uAt;uniform int uFormA,uFormB;uniform float uMix;
${FORMS}
vec2 map(vec3 p){vec2 a=form(uFormA,p);if(uMix<=0.||uFormA==uFormB)return a;vec2 b=form(uFormB,p);return vec2(mix(a.x,b.x,uMix),uMix<.5?a.y:b.y);}
void main(){
 vec2 u=gl_FragCoord.xy/uGrid*2.-1.-uAt.xy;u.x*=uAspect;
 vec3 ro=vec3(0.,0.,5.4)/uAt.z,rd=normalize(vec3(u/3.732,-1.));
 float c=dot(ro,rd),d2=dot(ro,ro)-c*c;O=vec4(0.);if(d2>1.45)return;
 mat3 T=transpose(uR);vec3 o=T*ro,d=T*rd;float t=-c-sqrt(1.45-d2);vec2 h=vec2(9.);bool hit=false;
 for(int i=0;i<64;i++){h=map(o+d*t);if(h.x<.002){hit=true;break;}t+=h.x*.95;if(t>-c+1.3)break;}
 if(!hit)return;
 vec3 p=o+d*t;vec2 e=vec2(.002,-.002);
 vec3 n=uR*normalize(e.xyy*map(p+e.xyy).x+e.yyx*map(p+e.yyx).x+e.yxy*map(p+e.yxy).x+e.xxx*map(p+e.xxx).x);
 float l=.2+.95*max(0.,dot(n,normalize(vec3(-1.5,3.,2.6))))+.5*max(0.,dot(n,normalize(vec3(3.5,-.6,2.))));
 float lit=h.y>.5&&h.y<1.5?1.:0.;if(h.y>2.5)l*=.165;
 O=vec4(min(l,1.),lit,0.,1.);
}`;

/**
 * One vertex per half cell of the screen. Each vertex knows its place in four materials
 * (0 particles, 1 LED lattice, 2 halftone, 3 dust) and travels between two of them.
 */
export const POINT_VS = `${HEAD}
uniform sampler2D uPts,uLight;uniform vec2 uRes,uCells;uniform float uPR,uT,uCell,uMix,uNp,uScroll,uStill,uPaper,uLed;
uniform mat3 uR;uniform vec4 uAtA,uAtB;uniform vec2 uClearA,uClearB;uniform ivec2 uA,uB;uniform vec2 uMouse;uniform vec3 uInk,uAcc,uDim;
out vec4 vC;out float vK;out float vS;
${FORMS}
struct Dot{vec2 p;float size;vec3 col;float a;float k;};
float hash(float n){return fract(sin(n*12.9898)*43758.5453);}
vec3 view(vec3 p,vec4 at){return uR*p*at.z;}
vec2 proj(vec3 v,vec4 at){return v.xy*3.732/(5.4-v.z)/vec2(uRes.x/uRes.y,1.)+at.xy;}
Dot particle(int f,vec4 at,float k,int sub){
 int i=int(k*uNp/(uCells.x*uCells.y));ivec2 sz=textureSize(uPts,0);int w=sz.x,h=sz.y/5;
 vec4 q=texelFetch(uPts,ivec2(i%w,f*h+i/w),0);vec3 v=view(q.xyz,at);float spark=step(hash(float(i)+3.),.035);
 float near=clamp(1.-((5.4-v.z)-4.6)*.75/max(1.,at.z),.18,1.);
 return Dot(proj(v,at),clamp(uRes.y/uPR/240.,1.6,3.)*uPR*5.4/(5.4-v.z),mix(uInk,uAcc,max(q.w,spark*.8)),(sub==0?1.:0.)*max(near,q.w*.9)*.9*at.w,0.);
}
Dot led(int f,vec4 at,float k,int sub){
 float n=uLed,all=n*n*n,cells=uCells.x*uCells.y;float i=floor(k*all/cells);bool first=sub==0&&(k<.5||floor((k-1.)*all/cells)!=i);
 float layer=floor(i/(n*n)),r=i-layer*n*n;vec3 g=vec3(mod(r,n),n-1.-layer,floor(r/n));float sp=1.47/(n-1.);vec3 p=(g-(n-1.)*.5)*sp;
 float a=uStill>.5?.5:uT*.4;vec3 s=vec3(p.x*cos(a)-p.z*sin(a),p.y,p.x*sin(a)+p.z*cos(a))/.74;vec2 d=form(f,s);
 float z=.2;vec3 c=uDim;if(d.y>.5&&d.y<1.5&&d.x<.1){c=uAcc;z=1.05;}else if(abs(d.x)<sp*.72){c=uInk;z=.95;}
 vec3 v=view(p,at);
 return Dot(proj(v,at),max(1.5*uPR,sp*.267*z*at.z*3.732/(5.4-v.z)*uRes.y),c,(first?1.:0.)*at.w,z<.5?0.:1.);
}
vec4 lit(vec2 c){return texelFetch(uLight,ivec2(c),0);}
Dot halftone(vec4 at,float k,int sub){
 vec2 cell=vec2(mod(k,uCells.x),uCells.y-1.-floor(k/uCells.x));vec2 h=cell*2.;
 vec4 a=lit(h),b=lit(h+vec2(1,0)),c=lit(h+vec2(0,1)),d=lit(h+vec2(1,1));float mx=max(max(a.y,b.y),max(c.y,d.y));
 vec2 o=vec2(float(sub&1),float(sub>>1));vec4 s=(a+b+c+d)*.25;float z=uCell;vec2 p=(cell+.5)*uCell;bool on=sub==0;
 if(mx>.2){s=lit(h+o);z*=.5;p=(h+o+.5)*z;on=true;}
 float lum=s.w>.02?s.x/(mx>.2?1.:max(s.w,.01)):0.,cover=s.w,ac=s.y;if(uPaper>.5)lum=clamp(1.12-lum,.06,1.);
 float r=s.w>.02?sqrt(clamp(max(lum,ac*.9)*1.15,0.,1.))*.47*(.35+.65*cover):0.;
 float wave=sin(cell.y*.35-uT*2.)*.5+.5;bool back=r<.05;
 vec2 ndc=p/uRes*2.-1.;
 return Dot(ndc,back?.2*uCell:2.*r*z,back?uDim:mix(uInk,uAcc,ac),(on?1.:0.)*(back?(mx>.2?0.:.55+.45*wave):1.)*at.w,1.);
}
Dot dust(vec4 at,float k,int sub){
 float a=hash(k+1.),b=hash(k*1.7+9.),z=.25+.75*hash(k*.37+4.);
 vec2 p=vec2(a*2.2-1.1,mod(b*2.2+uScroll*z*.55+uT*.004*z,2.2)-1.1);
 return Dot(p,(.8+1.5*z)*uPR,mix(uInk,uAcc,step(hash(k+7.),.05)),(sub==0&&hash(k+13.)<.05?1.:0.)*(.12+.5*z*z)*at.w,0.);
}
Dot at(ivec2 m,vec4 p,float k,int sub){
 if(m.x==0)return particle(m.y,p,k,sub);if(m.x==1)return led(m.y,p,k,sub);if(m.x==2)return halftone(p,k,sub);return dust(p,k,sub);
}
/* Points thin out towards the side where the text stands. */
float room(vec2 c,float x){return mix(.13,1.,clamp((x-c.x)/(c.y-c.x),0.,1.));}
float ease(float e){return e<.5?4.*e*e*e:1.-pow(-2.*e+2.,3.)*.5;}
void main(){
 int id=gl_VertexID;int sub=id&3;float k=float(id>>2);Dot d;
 if(uMix<=0.)d=at(uA,uAtA,k,sub);else if(uMix>=1.)d=at(uB,uAtB,k,sub);
 else{Dot a=at(uA,uAtA,k,sub),b=at(uB,uAtB,k,sub);
  float wait=(1.-(a.p.y+1.)*.5)*.4+hash(k+.5)*.08,e=ease(clamp((uMix*1.03-wait)/.55,0.,1.)),arc=sin(e*3.14159);
  float w=hash(k+21.)*6.2832;vec2 off=vec2(cos(w),sin(w))*arc*(.04+.12*hash(k+33.));if(uA.x==2&&uB.x==2)off=vec2(0.);
  d=Dot(mix(a.p,b.p,e)+off,mix(a.size,b.size,e),mix(a.col,b.col,e),mix(a.a,b.a,e),mix(a.k,b.k,e));}
 d.a*=mix(room(uClearA,d.p.x),room(uClearB,d.p.x),clamp(uMix,0.,1.));
 vec2 m=d.p-uMouse;m.x*=uRes.x/uRes.y;float l=length(m);
 if(l<.28){vec2 q=normalize(m+1e-5)*(.28-l)*.45;q.x/=uRes.x/uRes.y;d.p+=q;}
 gl_Position=d.a<.004?vec4(2.,2.,2.,1.):vec4(d.p,0.,1.);gl_PointSize=d.size+1.;vS=d.size+1.;vC=vec4(d.col,d.a);vK=max(d.k,uPaper);
}`;

export const POINT_FS = `${HEAD}
in vec4 vC;in float vK;in float vS;out vec4 O;
void main(){float d=length(gl_PointCoord-.5)*vS;float a=clamp(vS*.5-d,0.,1.)*vC.a;if(a<=0.)discard;O=vec4(vC.rgb*a,a*vK);}`;
