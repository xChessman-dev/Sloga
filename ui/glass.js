// One resting frame per window. Wake up only for input, layout or a moving lens.
(()=>{
 const canvas=document.getElementById('liquid');
 const dark=()=>document.documentElement.dataset.theme==='dark';
 const currentSky=()=>document.querySelector(dark()?'.sky.night':'.sky:not(.night)');
 let sky=currentSky();
 const gl=canvas.getContext('webgl2',{alpha:true,antialias:false,depth:false,stencil:false,powerPreference:'low-power'});
 const nav=document.querySelector('#pill'),mode=document.querySelector('#levels span'),theme=document.querySelector('#themes span'),speed=document.querySelector('#speeds span');
 const springs=new Map();
 let frame=0,last=0,until=0,ready=false,program,loc;
 const light={x:0,y:0,tx:0,ty:0,energy:0,target:0};
 const press={x:0,y:0,start:-1e4};
 const active=()=>motionOn()&&!document.body.classList.contains('sleep');
 const clamp=(n,lo,hi)=>Math.max(lo,Math.min(hi,n));
 function schedule(ms=0){
   if(ms)until=Math.max(until,performance.now()+ms);
   if(!frame&&!document.hidden)frame=requestAnimationFrame(tick);
 }
 function place(el,s){
   const vertical=el===nav;
   const distance=vertical?s.value:s.value*100;
   const stretch=Math.min(.18,Math.abs(s.velocity)*(vertical ? .00022 : .013));
   const along=1+stretch,across=1-.32*stretch;
   el.style.transform=vertical?'translateY('+distance+'px) scale('+across+','+along+')':
     'translateX('+distance+'%) scale('+along+','+across+')';
 }
 function aim(el,value,animate){
   let s=springs.get(el);
   if(!s){s={value:0,target:0,velocity:0};springs.set(el,s)}
   s.target=value;
   if(!animate||!active()){s.value=value;s.velocity=0;place(el,s);}
   schedule();
 }
 for(const el of [nav,mode,theme,speed])aim(el,Number(el.dataset.destination??(el===mode||el===theme&&dark()?1:0)),false);
 window.addEventListener('sloga-lens',e=>aim(e.detail.element,e.detail.value,e.detail.animate));
 // Closed-form response of a damped spring. Changes of target retain velocity;
 // the travel distance is independent of the display refresh rate.
 function integrate(s,dt){
   const offset=s.value-s.target;
   if(!active() || Math.abs(offset)+Math.abs(s.velocity)*.04<.001){
     s.value=s.target;s.velocity=0;return false;
   }
   const a=15,b=11,v=s.velocity,decay=Math.exp(-a*dt),cs=Math.cos(b*dt),sn=Math.sin(b*dt);
   s.value=s.target+decay*(offset*cs+(v+a*offset)/b*sn);
   s.velocity=decay*(v*cs-(a*v+(a*a+b*b)*offset)/b*sn);
   return true;
 }
 function tick(now){
   frame=0;
   if(document.hidden)return;
   const dt=last?clamp((now-last)/1000,.001,.04):.016;
   let moving=false;
   for(const [el,s] of springs){
     if(s.target===s.value && !s.velocity)continue;
     moving=integrate(s,dt)||moving;
     place(el,s);
   }
   const mix=1-Math.exp(-dt*21);
   for(const [prop,target,limit] of [['x','tx',.3],['y','ty',.3],['energy','target',.006]]){
     const delta=light[target]-light[prop];
     if(!active()||Math.abs(delta)<limit)light[prop]=light[target];
     else{light[prop]+=delta*mix;moving=true;}
   }
   const w=innerWidth,h=innerHeight;
   const x=(light.x/Math.max(1,w)-.5)*15*light.energy,y=(light.y/Math.max(1,h)-.5)*11*light.energy;
   const art=document.querySelector('.art');
   if(art.offsetWidth)art.style.transform='perspective(660px) rotateY('+x*.64+'deg) rotateX('+(-y*.5)+'deg) translate3d('+x*.6+'px,'+y*.65+'px,0)';
   if(ready&&w&&h)draw(w,h,now,x,y);
   if(active()&&(moving||now<until)){last=now;schedule();}
   else last=0;
 }
 function track(e){
   if(!active())return;
   if(!light.energy){light.x=e.clientX;light.y=e.clientY}
   light.tx=e.clientX;light.ty=e.clientY;light.target=1;schedule();
 }
 window.addEventListener('pointermove',track,{passive:true});
 window.addEventListener('pointerdown',e=>{
   if(!active()||e.button!==0||!e.target.closest('button,label,input,a,summary'))return;
   track(e);press.x=e.clientX;press.y=e.clientY;press.start=performance.now();schedule(460);
 },{passive:true});
 function reset(){
   light.target=0;press.start=-1e4;until=0;
   if(document.hidden&&frame){cancelAnimationFrame(frame);frame=0;}
   schedule();
 }
 window.addEventListener('blur',reset);
 window.addEventListener('focus',()=>schedule());
 document.documentElement.addEventListener('pointerleave',reset);
 reduced.addEventListener('change',reset);
 document.addEventListener('visibilitychange',reset);
 document.querySelector('main').addEventListener('scroll',()=>schedule(),{passive:true});
 document.querySelector('nav').addEventListener('click',()=>schedule(active()?480:0));
 window.addEventListener('resize',()=>schedule());
 const observer=new ResizeObserver(()=>schedule());
 const panes=[...document.querySelectorAll('aside, #pill, .shortcut, .glass, #levels span, #themes span, #speeds span')];
 for(const el of panes)observer.observe(el);
 new MutationObserver(()=>{if(!active())reset();}).observe(document.body,{attributes:true,attributeFilter:['class']});
 if(!gl)return;

 const vertex=`#version 300 es
   void main(){
     vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);
     gl_Position=vec4(p,0.,1.);
   }`;
 const fragment=`#version 300 es
   precision highp float;
   uniform sampler2D wallpaper;
   uniform vec2 screenSize, sourceSize, offset;
   uniform vec3 light, press;
   uniform vec4 box;
   uniform float pixelRatio, radius, depth, smallLens, opacity, night;
   out vec4 pixel;
   vec2 source(vec2 p){return (p-screenSize*.5-offset)/sourceSize+.5;}
   vec3 readSky(vec2 p,float mip){return textureLod(wallpaper,source(p),mip).rgb;}
   void main(){
     vec2 p=gl_FragCoord.xy/pixelRatio;p.y=screenSize.y-p.y;
     vec2 local=p-box.xy-.5*box.zw;
     vec2 q=abs(local)-.5*box.zw+radius;
     vec2 corners=max(q,0.);
     float d=radius-length(corners)-min(max(q.x,q.y),0.);
     if(d<0.) discard;
     vec2 n=sign(local)*(length(corners)>.001?normalize(corners):
         (q.x>q.y?vec2(1.,0.):vec2(0.,1.)));
     float bevel=min(depth,min(box.z,box.w)*.46);
     float t=clamp(1.-d/bevel,0.,1.);
     float slope=t*t*(1.9-.94*t);
     // Refraction through a rounded air/glass interface, IOR 1.47.
     float ray=asin(slope)-asin(slope/1.47);
     float shift=tan(ray)*bevel*(2.08+smallLens*.88);
     vec2 relative=light.xy-p;
     float nearLight=light.z*exp(-dot(relative,relative)/39800.);
     float dist=length(p-press.xy);
     float wave=0.;
     if(press.z<1.){
       float delta=(dist-press.z*178.)/27.;
       wave=exp(-delta*delta)*(1.-press.z);
     }
     vec2 bend=local*(.024+.07*smallLens)+n*shift;
     vec2 bent=p-bend+relative*nearLight*.083+normalize(p-press.xy+.001)*wave*6.5;
     // Keep the rim in focus. Use mipmapped taps for a soft, stable interior.
     float blur=mix(3.65,1.9,smallLens)*(1.-slope*.87);
     vec2 ca=n*(slope*2.35+.15);
     vec3 col=vec3(readSky(bent-ca,blur).r,readSky(bent,blur).g,readSky(bent+ca,blur).b);
     vec2 tap=vec2(3.5,2.1)*blur;
     vec3 haze=.25*(readSky(bent+tap,blur)+readSky(bent-tap,blur)
          +readSky(bent+vec2(-tap.y,tap.x),blur)+readSky(bent+vec2(tap.y,-tap.x),blur));
     col=mix(col,haze,(1.-slope)*.63);
     float edge=1.-smoothstep(.15,1.9,d);
     float reflected=1.-smoothstep(0.,2.8,abs(d-bevel*.39));
     vec2 sun=normalize(vec2(-.64,-.82)+nearLight*normalize(relative+.001)*.76);
     float incidence=dot(n,sun);
     float fresnel=pow(slope,3.);
     float shine=pow(max(incidence,0.),4.)+.64*pow(max(-incidence,0.),7.);
     vec3 pearl=mix(vec3(.5,.82,1.),vec3(1.,.75,.97),n.x*.5+.5);
     vec3 tint=mix(vec3(.96,.984,1.),vec3(.085,.12,.23),night);
     vec3 rim=mix(vec3(.94,.99,1.),vec3(.65,.82,1.),night);
     col=mix(col,tint,(.18+night*.14)*(1.-slope));
     col+=pearl*(.078*nearLight+.11*wave+.2*shine*slope)*(1.-night*.24);
     col+=rim*(edge*(.22+.48*shine)+.11*reflected*shine+.22*fresnel*nearLight)*(1.-night*.44);
     col-=vec3(.119,.093,.05)*slope*(1.-shine)*(1.-night*.58);
     pixel=vec4(clamp(col,0.,1.)*opacity,opacity);
   }`;
 function shader(type,source){
   const s=gl.createShader(type);
   gl.shaderSource(s,source);gl.compileShader(s);
   if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(s));
   return s;
 }
 let tex,request=0;
 // Only the active wallpaper occupies GPU memory. Ignore stale image loads
 // if the user switches twice before the SVG has finished decoding.
 function loadSky(){
   const id=++request;
   ready=false;
   document.body.classList.remove('liquid');
   sky=currentSky();
   const source=sky.cloneNode(true);
   source.removeAttribute('style');
   const image=new Image();
   image.onload=()=>{
     if(id!==request||gl.isContextLost())return;
     gl.bindTexture(gl.TEXTURE_2D,tex);
     gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,image);
     gl.generateMipmap(gl.TEXTURE_2D);
     if(gl.getError()!==gl.NO_ERROR)return;
     ready=true;schedule();
   };
   image.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(new XMLSerializer().serializeToString(source));
 }
 function init(){
   program=gl.createProgram();
   gl.attachShader(program,shader(gl.VERTEX_SHADER,vertex));
   gl.attachShader(program,shader(gl.FRAGMENT_SHADER,fragment));
   gl.linkProgram(program);
   if(!gl.getProgramParameter(program,gl.LINK_STATUS))return;
   gl.useProgram(program);
   loc=Object.fromEntries(['light','press','screenSize','sourceSize','offset','box','radius','depth','smallLens','opacity','pixelRatio','night'].map(k=>[k,gl.getUniformLocation(program,k)]));
   tex=gl.createTexture();
   gl.bindTexture(gl.TEXTURE_2D,tex);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
   loadSky();
 }
 function draw(w,h,now,x,y){
   const ratio=Math.min(devicePixelRatio,1.5,Math.sqrt(2350000/(w*h)));
   const width=Math.round(w*ratio),height=Math.round(h*ratio);
   if(canvas.width!==width||canvas.height!==height){
     canvas.width=width;canvas.height=height;gl.viewport(0,0,width,height);
   }
   const cover=Math.max(w/1060,h/720)*1.025;
   sky.style.transform='translate3d('+x+'px,'+y+'px,0) scale(1.025)';
   gl.disable(gl.SCISSOR_TEST);gl.clearColor(0,0,0,0);gl.clear(gl.COLOR_BUFFER_BIT);
   gl.enable(gl.SCISSOR_TEST);
   gl.uniform1f(loc.pixelRatio,ratio);gl.uniform2f(loc.screenSize,w,h);
   gl.uniform1f(loc.night,dark()?1:0);
   gl.uniform2f(loc.sourceSize,1060*cover,720*cover);gl.uniform2f(loc.offset,x,y);
   gl.uniform3f(loc.light,light.x,light.y,light.energy);
   gl.uniform3f(loc.press,press.x,press.y,Math.max(0,(now-press.start)/460));
   const page=document.querySelector('.view:not([hidden])');
   const alpha=page?Number(getComputedStyle(page).opacity):1;
   for(const el of panes){
     const r=el.getBoundingClientRect();
     if(!r.width||r.bottom<0||r.top>h)continue;
     const small=el===nav||el===mode||el===theme||el===speed;
     gl.scissor(Math.floor(r.x*ratio),Math.floor(height-r.bottom*ratio),Math.ceil(r.width*ratio)+1,Math.ceil(r.height*ratio)+1);
     gl.uniform4f(loc.box,r.x,r.y,r.width,r.height);
     gl.uniform1f(loc.radius,parseFloat(getComputedStyle(el).borderTopLeftRadius)||0);
     gl.uniform1f(loc.depth,small?13:el.matches('aside')?9:19);
     gl.uniform1f(loc.smallLens,small?1:0);
     gl.uniform1f(loc.opacity,el.closest('main')?alpha:1);
     gl.drawArrays(gl.TRIANGLES,0,3);
   }
   if(!document.body.classList.contains('liquid'))document.body.classList.add('liquid');
 }
 canvas.addEventListener('webglcontextlost',event=>{
   event.preventDefault();ready=false;document.body.classList.remove('liquid');
 });
 canvas.addEventListener('webglcontextrestored',init);
 window.addEventListener('sloga-theme',loadSky);
 init();
})();
