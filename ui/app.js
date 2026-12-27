'use strict';
const $=s=>document.querySelector(s), $$=s=>[...document.querySelectorAll(s)];
const send=(cmd,opts={})=>window.ipc.postMessage(JSON.stringify({cmd,...opts}));
const icon=name=>'<svg class="ico" aria-hidden="true"><use href="#i'+name+'"/></svg>';
const editor=$('#editor'), undoButton=$('#undo');
let cfg, seq=0, pending, toastTimer, pauseTimer, sample=0, kept='';
const edits=[];
const examples=[editor.value,'провреь `retrun $user;` и напши ответ','cosnt [user, setUser] = useSatte(null);','Привет, мир ка кдела?','мы поехал домой','она пришл домой','я хочу написат письмо','ты работаеш','привет мир как дела','helo alex i think we can finish it tomorow','ghbdtn rfr ltkf','я сегодян поеду к максиму в москву','если будешь дома напиши','я думаю что UserController уже работает'];
let demo=true;
const levelHelp={
 careful:'Исправляет очевидные опечатки. Не меняет грамматическую форму знакомых слов.',
 smart:'Восстанавливает пропущенные буквы и подбирает окончания по смыслу фразы.',
 maximum:'Ищет слова даже с двумя ошибками. Чаще меняет редкие слова — дважды нажмите Shift для отмены.'
};
const options=[
 ['spelling','Орфография','SpellCheck'],['punctuation','Пунктуация','Quote'],
 ['capitals','Заглавные буквы','CaseSensitive'],['layout','Смена раскладки','Languages'],
 ['code','Режим кодинга','CodeXml']
];
const programs=[
 ['codex.exe','Codex','CodeXml','Поле сообщения'],['telegram.exe','Telegram','Send'],['winword.exe','Microsoft Word','FileText'],['notepad.exe','Блокнот','NotebookPen'],
 ['chrome.exe','Google Chrome','Globe'],['browser.exe','Яндекс Браузер','Globe'],
 ['msedge.exe','Microsoft Edge','Globe'],['firefox.exe','Mozilla Firefox','Globe'],
 ['brave.exe','Brave','Globe'],['opera.exe','Opera','Globe']
];
function rows(target,items,apps=false){
  $(target).innerHTML=items.map(([flag,name,symbol,help],i)=>
     '<label class="setting"><span class="tile c'+(i%5)+'">'+icon(symbol)+'</span><span class="opt-label">'+name+(help?'<small>'+help+'</small>':'')+'</span>'+
     '<button type="button" class="switch" role="switch" aria-label="'+name+'" '+(apps?'data-exe':'data-flag')+'="'+flag+'" aria-checked="false"></button></label>').join('');
}
rows('#options',options);
rows('#app-list',programs,true);
rows('#code-options',[
 ['code','Режим кодинга','CodeXml','Сохранять регистр, переменные и строки в коде.'],
 ['fix_keywords','Исправлять ключевые слова','SpellCheck','Только явные опечатки в выбранных языках, например retrun → return.']
]);
rows('#settings-list',[
  ['learn','Запоминать отмены','BookMarked','После отмены замены слова добавлять его в исключения.'],
  ['motion','Анимации','Sparkles','Блики на стекле и световая волна при исправлении текста.']
]);
$$('[data-i]').forEach(el=>el.insertAdjacentHTML('afterbegin',icon(el.dataset.i)));
function toast(text){
  clearTimeout(toastTimer);
  const el=$('#toast');el.textContent=text;el.hidden=false;
  toastTimer=setTimeout(()=>el.hidden=true,2600);
}
function save(){send('save',{cfg});}
function sync(){
  $$('#levels button').forEach((el,i)=>{
    const active=cfg.level===el.dataset.level;
    el.setAttribute('aria-pressed',String(active));
    if(active){
      $('#levels').style.setProperty('--index',i);
      $('#open-level span').textContent=el.textContent;
      $('#level-help').textContent=levelHelp[cfg.level];
    }
  });
  $$('[data-flag]').forEach(el=>el.setAttribute('aria-checked',String(cfg[el.dataset.flag])));
  $$('[data-exe]').forEach(el=>el.setAttribute('aria-checked',String(!!cfg.apps[el.dataset.exe])));
  $('#banner').classList.toggle('paused',!cfg.enabled);
  $('#status').textContent=cfg.enabled?'Включена':'На паузе';
  $('#apply').disabled=!cfg.enabled;
  document.body.classList.toggle('still',!cfg.motion);
  syncCoding();
  for(const key of ['delay','telegram_delay']){
    $('#'+key).value=cfg[key];$('#'+key+'-value').textContent=cfg[key]+' мс';
  }
  if(!$('#words').hidden) renderWords();
}
$('#open-level').onclick=()=>{
  $('nav button[data-page=settings]').click();
  $('#levels button[aria-pressed=true]').focus({preventScroll:true});
};
$$('#levels button').forEach(el=>el.onclick=()=>{
  if(!cfg||el.dataset.level===cfg.level)return;
  invalidate();
  cfg.level=el.dataset.level;
  sync();save();
});
const tech=[
 ['php','PHP','#7568c8'],['html','HTML','#da562c'],['css','CSS','#426be8'],['js','JavaScript','#d29a09'],['ts','TypeScript','#2074c9'],
 ['laravel','Laravel','#f34444'],['react','React','#009fc6'],['vue','Vue','#0aae80'],['java','Java','#d56720'],['rust','Rust','#955334']
];
const presets=[
 ['Laravel + React',['php','laravel','html','css','ts','react']],
 ['Laravel + Vue',['php','laravel','html','css','js','vue']],
 ['React + TS',['html','css','ts','react']],
 ['Rust + React',['rust','html','css','ts','react']]
];
function setStack(keys){
  cfg.languages=[...new Set(keys)];
  invalidate();syncCoding();save();
}
function activeStack(keys){
  return keys.length===cfg.languages.length&&keys.every(key=>cfg.languages.includes(key));
}
function presetButton(name,keys){
  const btn=document.createElement('button');
  btn.type='button';btn.className='stack-btn';btn.textContent=name;
  btn.title=tech.filter(([key])=>keys.includes(key)).map(([,label])=>label).join(', ');
  btn.onclick=()=>setStack(keys);return btn;
}
const presetButtons=presets.map(([label,keys])=>{
  const button=presetButton(label,keys);$('#presets').append(button);return button;
});
for(const [key,label,color] of tech){
  const btn=document.createElement('button');
  btn.dataset.tech=key;btn.style.setProperty('--tech',color);
  btn.innerHTML='<i aria-hidden="true"></i>'+label+icon('Check');
  btn.onclick=()=>setStack(cfg.languages.includes(key)?cfg.languages.filter(k=>k!==key):[...cfg.languages,key]);
  $('#technologies').append(btn);
}
$('#select-all').onclick=()=>setStack(cfg.languages.length===tech.length?[]:tech.map(([key])=>key));
$('#new-stack').onsubmit=e=>{
  e.preventDefault();
  const name=$('#stack-name').value.trim();
  if(!name||!cfg.languages.length)return;
  if(Object.hasOwn(cfg.stacks,name)||presets.some(([label])=>label===name)){toast('Набор с таким названием уже есть');return;}
  cfg.stacks={...cfg.stacks,[name]:[...cfg.languages]};
  e.target.reset();syncCoding();save();toast('Набор сохранён');
};
function syncCoding(){
  const selected=cfg.languages;
  $('#code-options [data-flag=fix_keywords]').disabled=!cfg.code;
  $('#save-stack').disabled=!selected.length;
  $('#select-all').textContent=selected.length===tech.length?'Снять все':'Выбрать все';
  $$('[data-tech]').forEach(btn=>btn.setAttribute('aria-pressed',String(selected.includes(btn.dataset.tech))));
  presetButtons.forEach((btn,i)=>btn.setAttribute('aria-pressed',String(activeStack(presets[i][1]))));
  const implied=new Set();
  const needs={laravel:['php'],react:['js','html'],ts:['js'],vue:['js','html','css']};
  for(const key of selected)for(const base of needs[key]||[])if(!selected.includes(base))implied.add(base);
  const included=tech.filter(([key])=>implied.has(key)).map(([,label])=>label).join(', ');
  $('#stack-note').textContent=!cfg.code?'Режим выключен. Выбор языков сохранится.':
    !cfg.fix_keywords?'Код защищён от обычной автокоррекции. Правка ключевых слов выключена.':
    !selected.length?'Выберите один или несколько языков для правки ключевых слов.':
    included?'В выбранный набор также входят правила '+included+'.':'Можно выбрать несколько языков и сохранить сочетание под своим названием.';
  const saved=$('#saved-stacks');
  saved.replaceChildren();saved.hidden=!Object.keys(cfg.stacks).length;
  for(const [name,keys] of Object.entries(cfg.stacks)){
    const row=document.createElement('div');row.className='saved-stack';
    const btn=presetButton(name,keys);btn.setAttribute('aria-pressed',String(activeStack(keys)));
    const remove=document.createElement('button');remove.className='icon-btn';
    remove.title='Удалить набор';remove.setAttribute('aria-label','Удалить набор '+name);
    remove.innerHTML=icon('Trash2');
    remove.onclick=()=>{
      if(!remove.dataset.confirm){
        remove.dataset.confirm='yes';remove.textContent='Удалить?';remove.classList.add('confirm');
        setTimeout(()=>{delete remove.dataset.confirm;remove.classList.remove('confirm');remove.innerHTML=icon('Trash2');},3500);
        return;
      }
      delete cfg.stacks[name];syncCoding();save();toast('Набор удалён');
    };
    row.append(btn,remove);saved.append(row);
  }
}
$$('.switch').forEach(el=>el.onclick=()=>{
  if(!cfg)return;
  const obj=el.dataset.exe?cfg.apps:cfg,k=el.dataset.exe||el.dataset.flag;
  obj[k]=!obj[k];sync();save();
  if(!cfg.enabled)invalidate();
});
for(const key of ['delay','telegram_delay']){
  $('#'+key).oninput=e=>$('#'+key+'-value').textContent=e.target.value+' мс';
  $('#'+key).onchange=e=>{cfg[key]=+e.target.value;save();};
}
const pill=document.createElement('div');pill.id='pill';$('nav').prepend(pill);
$$('nav button').forEach(el=>{
  const label=el.textContent;
  el.title=label;el.setAttribute('aria-label',label);
  el.onclick=()=>{
    if(el.hasAttribute('aria-current'))return;
    $$('nav button').forEach(b=>b.removeAttribute('aria-current'));
    el.setAttribute('aria-current','page');
    pill.style.transform='translateY('+el.offsetTop+'px)';
    $$('.view').forEach(v=>{v.hidden=v.id!==el.dataset.page;v.classList.toggle('enter',!v.hidden)});
    $('#page-title').textContent=label;$('main').scrollTop=0;
    if(el.dataset.page==='words')renderWords();
  }
});
$$('[data-win]').forEach(el=>el.onclick=()=>send(el.dataset.win));
for(const el of [$('#bar'),$('.brand')]){
  el.onmousedown=e=>{if(e.button===0&&!e.target.closest('button'))send(e.detail===2?'maximize':'drag')};
}
$('#exit').onclick=()=>send('quit');
window.addEventListener('blur',()=>document.body.classList.add('sleep'));
window.addEventListener('focus',()=>document.body.classList.remove('sleep'));
document.addEventListener('keydown',e=>{if(e.ctrlKey&&['r','+','-','=','0'].includes(e.key)||e.key==='F5')e.preventDefault()});
function renderWords(){
 const query=$('#query').value.toLowerCase(),entries=$('#entries');
 const all=Object.entries(cfg.words).sort(([a],[b])=>a.localeCompare(b,'ru'));
 const matches=all.filter(([k,v])=>k.includes(query)||v.toLowerCase().includes(query));
 $('#word-count').textContent='Словарь ('+all.length+')';
 entries.replaceChildren();
 if(!matches.length){
   const empty=document.createElement('div');empty.className='empty';
   empty.innerHTML=icon('BookOpen')+(query?'Совпадений нет':'Здесь появятся ваши слова и исключения');
   entries.append(empty);
 }
 for(const [k,v] of matches){
   const row=document.createElement('div');row.className='entry';
   row.innerHTML='<span></span>'+icon('ArrowRight')+'<span></span><button class="icon-btn" title="Удалить">'+icon('Trash2')+'</button>';
   row.firstChild.textContent=k;row.children[2].textContent=v||'Без исправлений';
   row.lastChild.setAttribute('aria-label','Удалить '+k);
   row.lastChild.onclick=()=>{delete cfg.words[k];save();renderWords();toast('Слово удалено')};
   entries.append(row);
 }
}
$('#query').oninput=renderWords;
$('#add-word').onsubmit=e=>{
  e.preventDefault();
  const key=$('#before').value.trim().toLowerCase(),value=$('#after').value.trim();
  if(!key)return;
  cfg.words[key]=value;
  save();e.target.reset();$('#query').value='';renderWords();toast('Слово сохранено');
};
let sweeping=[];
function stopLight(){
 for(const animation of sweeping)animation.cancel();
 sweeping=[];
 document.querySelectorAll('.sweep,.prior-text').forEach(el=>el.remove());
}
function sweep(oldValue,newValue,reverse=false){
 stopLight();
 if(!cfg.motion || matchMedia('(prefers-reduced-motion: reduce)').matches || !editor.clientWidth)return;
 let pos=0;
 while(pos<oldValue.length && pos<newValue.length && oldValue[pos]===newValue[pos])pos++;
 while(pos && !/\s/.test(newValue[pos-1]))pos--;
 const ms=/\s/.test(newValue.slice(pos).trim())?350:150;
 const paper=editor.parentElement, cs=getComputedStyle(editor);
 // Mirror the textarea's line wrapping, then illuminate only the visible text.
 const mirror=document.createElement('div');
 mirror.className='text-copy';
 Object.assign(mirror.style,{font:cs.font,lineHeight:cs.lineHeight,letterSpacing:cs.letterSpacing,padding:cs.padding,width:editor.clientWidth+'px'});
 mirror.textContent=newValue;
 if(!mirror.firstChild)return;
 document.body.append(mirror);
 const range=new Range();
 range.setStart(mirror.firstChild,pos);
 range.setEnd(mirror.firstChild,newValue.length);
 const rects=[...range.getClientRects()];
 mirror.remove();
 const x=editor.offsetLeft,y=editor.offsetTop-editor.scrollTop;
 for(const rect of rects){
   if(rect.width<1 || rect.top+y<editor.offsetTop || rect.bottom+y>editor.offsetTop+editor.clientHeight)continue;
   const stripe=document.createElement('span');
   stripe.className='sweep';
   Object.assign(stripe.style,{left:(x+rect.left-3)+'px',top:(y+rect.top-2)+'px',width:(rect.width+6)+'px',height:(rect.height+5)+'px'});
   const band=document.createElement('i');stripe.append(band);paper.append(stripe);
   const tween=band.animate([{transform:'translateX(-104%)'},{transform:'translateX(130%)'}],
    {duration:ms,direction:reverse?'reverse':'normal',easing:'ease-in-out'});
   sweeping.push(tween);tween.onfinish=()=>stripe.remove();
 }
 // The field already contains the result. A visual copy reveals the new text
 // without delaying typing, replaying keys, or changing the active selection.
 if(!rects.length || editor.scrollTop)return;
 const copy=document.createElement('div');
 copy.className='prior-text';copy.setAttribute('aria-hidden','true');
 copy.textContent=oldValue;
 Object.assign(copy.style,{position:'absolute',pointerEvents:'none',whiteSpace:'pre-wrap',overflowWrap:'break-word',overflow:'hidden',
   left:x+'px',top:y+'px',height:editor.clientHeight+'px',width:editor.clientWidth+'px',padding:cs.padding,font:cs.font,
   fontSize:cs.fontSize,lineHeight:cs.lineHeight,letterSpacing:cs.letterSpacing,color:cs.color});
 paper.append(copy);
 const left=Math.max(0,Math.min(...rects.map(r=>r.left))-3);
 const right=Math.max(0,editor.clientWidth-Math.max(...rects.map(r=>r.right))-3);
 const opts={duration:ms,easing:'ease-in-out'};
 const reveal=editor.animate([{clipPath:'inset(0 '+(reverse?0:(editor.clientWidth-left))+'px 0 '+(reverse?(editor.clientWidth-right):0)+'px)'},{clipPath:'inset(0 0 0 0)'}],opts);
 const hide=copy.animate([{clipPath:'inset(0 '+(reverse?right:0)+'px 0 '+(reverse?0:left)+'px)'},{clipPath:reverse?'inset(0 100% 0 0)':'inset(0 0 0 100%)'}],opts);
 hide.onfinish=()=>copy.remove();
 sweeping.push(reveal,hide);
}
editor.addEventListener('pointerdown',stopLight);
editor.addEventListener('scroll',stopLight);
function invalidate(){
 stopLight();
  clearTimeout(pauseTimer);seq++;pending=null;
}
function resetEditor(value,label){
 demo=!!label;
 invalidate();edits.length=0;kept='';undoButton.disabled=true;editor.value=value;$('#result').textContent=label;
}
function check(mode){
 if(!cfg?.enabled||!editor.value.trim())return;
 if(mode!=='all' && (editor.selectionStart!==editor.value.length||editor.selectionEnd!==editor.selectionStart))return;
 const prefix=mode!=='all' && editor.value.startsWith(kept)?kept:'';
 pending={id:++seq,original:editor.value,mode,prefix};
 send('correct',{id:seq,input:editor.value.slice(prefix.length),mode,start:!prefix||/[.!?]\s*$/.test(prefix)});
}
function undo(){
 invalidate();
 const previous=edits.pop();
 if(!previous)return;
 if(editor.value.startsWith(previous.text)){
   const oldValue=editor.value;
   editor.value=previous.original+editor.value.slice(previous.text.length);
   sweep(oldValue,editor.value,true);
   kept=editor.value;
   if(previous.learn.length && cfg.learn){send('learn',{words:previous.learn});toast(previous.learn.length===1?'Слово добавлено в исключения':'Слова добавлены в исключения')}
   $('#result').textContent='Отменено';
 }else{edits.length=0}
 undoButton.disabled=!edits.length;
 editor.focus();editor.setSelectionRange(editor.value.length,editor.value.length);
}
$('#clear').onclick=()=>{resetEditor('','');editor.focus()};
$('#shuffle').onclick=()=>{sample=(sample+1)%examples.length;resetEditor(examples[sample],'Пример')};
$('#apply').onclick=()=>{
 invalidate();
 if(!editor.value.trim()){editor.focus();return;}
 check('all');
};
undoButton.onclick=undo;
editor.oninput=e=>{
 demo=false;
 invalidate();
 if(e.isComposing)return;
 if(edits.length&&!editor.value.startsWith(edits.at(-1).text)){edits.length=0;undoButton.disabled=true}
 $('#result').textContent='';
 if(/\s$/u.test(editor.value))check('space');
 pauseTimer=setTimeout(()=>check('pause'),cfg.delay);
};
let lastTap=-Infinity,shift=false;
document.addEventListener('keydown',e=>{
 if(e.key==='Shift'&&!e.altKey&&!e.ctrlKey&&!e.metaKey){shift=true}
 else{shift=false;lastTap=-Infinity}
});
document.addEventListener('keyup',e=>{
 if(e.key==='Shift'&&shift&&!$('#home').hidden){
   const now=performance.now();
   if(now-lastTap<420){undo();lastTap=-Infinity}else lastTap=now;
   shift=false;
 }
});
window.receive=msg=>{
 if(msg.cfg){
   cfg=msg.cfg;sync();
   $('#warning').hidden=msg.available;
   if(msg.failed)toast('Не удалось сохранить настройки на диске');
   return;
 }
 if(!pending||msg.id!==pending.id||editor.value!==pending.original)return;
 const {learn}=msg.result,{original,mode,prefix}=pending,text=prefix+msg.result.text;pending=null;
 if(mode!=='all' && (editor.selectionStart!==original.length||editor.selectionEnd!==original.length))return;
 if(text===original){
   if(mode==='all')$('#result').textContent='Нет правок';
   return;
 }
 edits.push({original,text,learn:demo?[]:learn});
 if(edits.length>16)edits.shift();
 editor.value=text;
 editor.setSelectionRange(text.length,text.length);
 undoButton.disabled=false;
 $('#result').textContent='Исправлено';
 sweep(original,text);
};
send('ready');
