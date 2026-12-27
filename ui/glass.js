// The SVG is the optical source as well as the no-WebGL fallback. One canvas
// draws all lenses, on demand, underneath normal accessible HTML controls.
(()=>{
 const canvas=document.getElementById('liquid');
 const sky=document.querySelector('.sky');
 const reduce=matchMedia('(prefers-reduced-motion: reduce)');
 const gl=canvas.getContext('webgl2',{alpha:true,antialias:false,depth:false,stencil:false,powerPreference:'low-power'});
 if(!gl)return;

 const vertex=`#version 300 es
   void main(){
     vec2 p=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);
     gl_Position=vec4(p,0.,1.);
   }`;
 const fragment=`#version 300 es
   precision highp float;
   uniform sampler2D wallpaper;
   uniform vec2 screenSize, sourceSize, pointer;
   uniform vec4 box;
   uniform float pixelRatio, radius, depth;
   out vec4 pixel;
   vec2 source(vec2 p){return (p-screenSize*.5)/sourceSize+.5;}
   void main(){
     vec2 p=gl_FragCoord.xy/pixelRatio;
     p.y=screenSize.y-p.y;
     vec2 local=p-box.xy-.5*box.zw;
     vec2 q=abs(local)-.5*box.zw+radius;
     vec2 corners=max(q,0.);
     float d=radius-length(corners)-min(max(q.x,q.y),0.);
     if(d<0.) discard;
     vec2 n=sign(local)*(length(corners)>.001?normalize(corners):
         (q.x>q.y?vec2(1.,0.):vec2(0.,1.)));
     // Lens surface rises rapidly at the rim, then flattens toward the centre.
     float bevel=min(depth,min(box.z,box.w)*.34);
     float slope=1.-smoothstep(0.,bevel,d);
     float a=asin(min(.993,slope));
     float shift=tan(a-asin(sin(a)/1.49))*bevel*2.75;
     vec2 fromLight=p-pointer;
     float proximity=exp(-dot(fromLight,fromLight)/22500.);
     vec2 bent=p-local*.028-n*shift-fromLight*proximity*.052;
     vec2 chroma=n*slope*1.6;
     float lod=mix(2.15,.45,slope);
     vec3 tint=vec3(textureLod(wallpaper,source(bent-chroma),lod).r,
                    textureLod(wallpaper,source(bent),lod).g,
                    textureLod(wallpaper,source(bent+chroma),lod).b);
     float highlight=dot(n,normalize(vec2(-.45,-1.)+proximity*normalize(-fromLight+vec2(.01))));
     float edge=1.-smoothstep(0.,1.8,d);
     float internal=1.-smoothstep(0.,2.8,abs(d-bevel*.42));
     tint=mix(tint,vec3(.96,.985,1.),.15*(1.-slope));
     tint+=vec3(.17,.18,.2)*(max(highlight,0.)*slope+proximity*.32);
     tint+=edge*(.23+.36*abs(highlight))+internal*.075;
     tint-=vec3(.1,.085,.045)*slope*max(-highlight,0.);
     pixel=vec4(tint,1.);
   }`;
 function shader(type,source){
   const s=gl.createShader(type);
   gl.shaderSource(s,source);gl.compileShader(s);
   if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(s));
   return s;
 }
 const image=new Image();
 let ready=false,pending=0,until=0,loc;
 const light=[-500,-500];
 function init(){
   const program=gl.createProgram();
   gl.attachShader(program,shader(gl.VERTEX_SHADER,vertex));
   gl.attachShader(program,shader(gl.FRAGMENT_SHADER,fragment));
   gl.linkProgram(program);
   if(!gl.getProgramParameter(program,gl.LINK_STATUS))return;
   gl.useProgram(program);
   loc=Object.fromEntries(['pointer','screenSize','sourceSize','box','radius','depth','pixelRatio'].map(k=>[k,gl.getUniformLocation(program,k)]));
   const tex=gl.createTexture();
   gl.bindTexture(gl.TEXTURE_2D,tex);
   gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,image);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
   gl.generateMipmap(gl.TEXTURE_2D);
   if(gl.getError()!==gl.NO_ERROR)return;
   ready=true;
   schedule();
 }
 function draw(now){
   pending=0;
   if(!ready||document.hidden)return;
   const w=innerWidth,h=innerHeight,ratio=Math.min(devicePixelRatio,1.5);
   const width=Math.round(w*ratio),height=Math.round(h*ratio);
   if(canvas.width!==width||canvas.height!==height){
     canvas.width=width;canvas.height=height;
     gl.viewport(0,0,width,height);
   }
   gl.disable(gl.SCISSOR_TEST);
   gl.clearColor(0,0,0,0);gl.clear(gl.COLOR_BUFFER_BIT);
   gl.enable(gl.SCISSOR_TEST);
   gl.uniform1f(loc.pixelRatio,ratio);
   gl.uniform2f(loc.screenSize,w,h);
   gl.uniform2fv(loc.pointer,light);
   const cover=Math.max(w/1060,h/720);
   gl.uniform2f(loc.sourceSize,1060*cover,720*cover);
   for(const el of document.querySelectorAll('aside, #pill, .shortcut, .view:not([hidden]) .glass')){
     const r=el.getBoundingClientRect();
     if(!r.width||r.bottom<0||r.top>h) continue;
     gl.scissor(Math.floor(r.x*ratio),Math.floor(height-r.bottom*ratio),Math.ceil(r.width*ratio)+1,Math.ceil(r.height*ratio)+1);
     gl.uniform4f(loc.box,r.x,r.y,r.width,r.height);
     gl.uniform1f(loc.radius,parseFloat(getComputedStyle(el).borderTopLeftRadius)||0);
     gl.uniform1f(loc.depth,el.id==='pill'?11:el.matches('aside')?9:17);
     gl.drawArrays(gl.TRIANGLES,0,3);
   }
   if(!document.body.classList.contains('liquid'))document.body.classList.add('liquid');
   if(now<until)schedule();
 }
 function schedule(ms=0){
   if(!ready)return;
   if(ms)until=performance.now()+ms;
   if(!pending)pending=requestAnimationFrame(draw);
 }
 const moving=()=>!reduce.matches&&!document.body.classList.contains('still');
 window.addEventListener('pointermove',e=>{
   if(!moving())return;
   if(Math.hypot(light[0]-e.clientX,light[1]-e.clientY)<4)return;
   light[0]=e.clientX;light[1]=e.clientY;schedule();
 },{passive:true});
 function reset(){light.fill(-500);schedule()}
 window.addEventListener('blur',reset);
 document.documentElement.addEventListener('pointerleave',reset);
 reduce.addEventListener('change',reset);
 document.addEventListener('visibilitychange',reset);
 document.querySelector('main').addEventListener('scroll',()=>schedule(),{passive:true});
 document.querySelector('nav').addEventListener('click',()=>schedule(moving()?460:0));
 window.addEventListener('resize',()=>schedule());
 const observer=new ResizeObserver(()=>schedule());
 document.querySelectorAll('aside,.glass,.shortcut,main').forEach(el=>observer.observe(el));
 new MutationObserver(()=>{if(!moving())reset();}).observe(document.body,{attributes:true,attributeFilter:['class']});
 canvas.addEventListener('webglcontextlost',event=>{
   event.preventDefault();ready=false;document.body.classList.remove('liquid');
 });
 canvas.addEventListener('webglcontextrestored',init);
 image.onload=init;
 image.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(new XMLSerializer().serializeToString(sky));
})();
