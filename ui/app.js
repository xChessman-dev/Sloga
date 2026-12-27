'use strict';
const $=s=>document.querySelector(s), $$=s=>[...document.querySelectorAll(s)];
const send=(cmd,opts={})=>window.ipc.postMessage(JSON.stringify({cmd,...opts}));
const icon=name=>'<svg class="ico" aria-hidden="true"><use href="#i'+name+'"/></svg>';
const editor=$('#editor'), undoButton=$('#undo');
let cfg, seq=0, pending, toastTimer, pauseTimer, sample=0, kept='';
const edits=[];
const examples=[editor.value,'провреь `retrun $user;` и напши ответ','cosnt [user, setUser] = useSatte(null);','Привет, мир ка кдела?','мы поехал домой','она пришл домой','я хочу написат письмо','ты работаеш','привет мир как дела','helo alex i think we can finish it tomorow','ghbdtn rfr ltkf','я сегодян поеду к максиму в москву','если будешь дома напиши','я думаю что UserController уже работает'];
let demo=true,capsSpan=0,capsDown=false,keepCaps=false;
editor.addEventListener('keydown',e=>{
  capsDown=e.getModifierState('CapsLock');
  if(e.key==='CapsLock'||!capsDown||e.ctrlKey||e.altKey||e.metaKey||e.key.startsWith('Arrow')){
    capsSpan=0;
    if(e.key==='CapsLock'||!capsDown)keepCaps=false;
  }
});
editor.addEventListener('blur',()=>{capsSpan=0;capsDown=false;});
editor.addEventListener('pointerdown',()=>{capsSpan=0;});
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
 ['codex.exe','Codex','CodeXml','Ожидаю ввод или Ctrl+V в поле сообщения'],['telegram.exe','Telegram','Send'],['winword.exe','Microsoft Word','FileText'],['notepad.exe','Блокнот','NotebookPen'],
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
rows('#general-apps',[['other_apps','Остальные приложения','Monitor','Проверять доступные поля в программах без профиля. Добавьте приложение ниже, чтобы сделать исключение.']]);
const checkMessages={
 protected:'Поле защищено или формат текста не поддерживается',
 unavailable:'Windows не дала доступ к тексту поля',
 selection:'Поставьте курсор в конец текста без выделения',
 toolong:'Вставлено больше 1600 символов',
 unchanged:'Проверено, новых правок нет',
 unconfirmed:'Не удалось подтвердить замену. Проверьте текст',
 changed:'Исправлено',
 undone:'Правка отменена'
};
rows('#code-options',[
 ['code','Режим кодинга','CodeXml','Сохранять регистр, переменные и строки в коде.'],
 ['fix_keywords','Исправлять ключевые слова','SpellCheck','Только явные опечатки в выбранных языках, например retrun → return.']
]);
rows('#settings-list',[
  ['smart_caps','Случайный Caps Lock','CaseSensitive','Исправлять регистр обычных фраз и выключать Caps Lock после замены. Короткие фразы и знакомые аббревиатуры сохраняются.'],
  ['switch_layout','Переключать язык клавиатуры','Languages','После исправления раскладки продолжать ввод на нужном языке. При вставке язык останется прежним.'],
  ['suggestions','Подсказывать продолжение','Keyboard','Tab принимает подсказку у курсора, Esc скрывает её.'],
  ['personalize','Обучаться на моём вводе','BookOpen','Хранить на этом ПК отдельные слова, опечатки и пары слов. После трёх повторов Sloga учитывает новое имя или слово.'],
  ['statistics','Считать статистику','Timer','Считать слова, исправления, отмены и сэкономленные нажатия.'],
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
const reduced=matchMedia('(prefers-reduced-motion: reduce)');
const motionOn=()=>cfg?.motion!==false&&!reduced.matches&&!document.hidden;
function moveLens(element,value){
  if(element.dataset.destination===String(value))return;
  const first=element.dataset.destination===undefined;
  element.dataset.destination=String(value);
  window.dispatchEvent(new CustomEvent('sloga-lens',{detail:{element,value,animate:!first&&motionOn()}}));
}
function setRange(input){
  const ratio=(+input.value-input.min)/(input.max-input.min);
  input.style.setProperty('--progress',ratio);
  $('#'+input.id+'-value').textContent=input.value+' мс';
}
const timing=JSON.parse($('#timing').textContent);
const speedHelp={
 adaptive:'Подстраивается под ваш темп. При быстром наборе проверка начинается раньше, при медленном остаётся время дописать слово.',
 instant:'Минимальная пауза. При медленном наборе правка может появиться до окончания слова.',
 fast:'Короткая пауза для повседневной переписки. Слова проверяются сразу после пробела.',
 calm:'Больше времени на обдумывание фразы. Слова по-прежнему проверяются после пробела.',
 manual:'Настройте паузу перед проверкой фразы отдельно для Telegram и остальных приложений.'
};
let lastInput=null,averageGap=timing.start,wordTimer;
function editorDelays(now,paste){
  const gap=lastInput===null?timing.idle:now-lastInput;
  lastInput=paste?null:now;
  averageGap=paste||gap>=timing.idle?timing.start:
     Math.floor((3*averageGap+Math.min(350,Math.max(15,Math.floor(gap)))+2)/4);
  const rows=timing[cfg.speed];
  const d=(rows.find(row=>averageGap<=row.limit)||rows[0]).desktop;
  return cfg.speed==='manual'?{...d,pause:cfg.delay,end:Math.min(d.end,cfg.delay),paste:Math.max(120,cfg.delay)}:d;
}
function syncSpeed(){
  const rows=timing[cfg.speed];
  const manual=cfg.speed==='manual';
  $$('#speeds button').forEach((el,i)=>{
    const selected=el.dataset.speed===cfg.speed;
    el.setAttribute('aria-pressed',String(selected));
    if(selected)moveLens($('#speeds span'),i);
  });
  $('#manual-delays').hidden=!manual;
  $('#speed-values').hidden=manual;
  $('#speed-help').textContent=speedHelp[cfg.speed];
  if(manual)return;
  const show=(id,field,app='desktop')=>{
    const low=rows[0][app][field],high=rows.at(-1)[app][field];
    $('#speed-'+id).textContent=(low===high?low:low+'–'+high)+' мс';
  };
  show('word','word');show('end','end');show('chat','pause','telegram');show('other','pause');
}
$$('#speeds button').forEach(el=>el.onclick=()=>{
  if(!cfg||el.dataset.speed===cfg.speed)return;
  invalidate();lastInput=null;
  cfg.speed=el.dataset.speed;
  syncSpeed();save();
  if(motionOn()){
    const panel=cfg.speed==='manual'?$('#manual-delays'):$('#speed-values');
    panel.animate([{opacity:.3,transform:'translateY(4px)'},{opacity:1,transform:'none'}],{duration:190,easing:'ease-out'});
  }
});
function sync(){
  syncSpeed();
  const root=document.documentElement;
  document.body.classList.toggle('still',!cfg.motion);
  if(root.dataset.theme!==cfg.theme){
    root.dataset.theme=cfg.theme;
    window.dispatchEvent(new Event('sloga-theme'));
  }
  $$('#themes button').forEach((el,i)=>{
    const active=cfg.theme===el.dataset.look;
    el.setAttribute('aria-pressed',String(active));
    if(active)moveLens($('#themes span'),i);
  });
  $$('#levels button').forEach((el,i)=>{
    const active=cfg.level===el.dataset.level;
    el.setAttribute('aria-pressed',String(active));
    if(active){
      moveLens($('#levels span'),i);
      $('#open-level span').textContent=el.textContent;
      $('#level-help').textContent=levelHelp[cfg.level];
    }
  });
  $$('[data-flag]').forEach(el=>el.setAttribute('aria-checked',String(cfg[el.dataset.flag])));
  $('[data-flag=switch_layout]').disabled=!cfg.layout;
  programRows();
  renderTemplates();
  if(document.activeElement!==$('#local-model'))$('#local-model').value=cfg.local_model;
  if(!$('#stats').hidden)stats();
  $('#banner').classList.toggle('paused',!cfg.enabled);
  $('#status').textContent=cfg.enabled?'Включена':'На паузе';
  $('#apply').disabled=!cfg.enabled;
  syncCoding();
  for(const key of ['delay','telegram_delay']){
    const range=$('#'+key);
    range.value=cfg[key];setRange(range);
  }
  if(!$('#words').hidden) renderWords();
}
$$('#themes button').forEach(el=>el.onclick=()=>{
  if(!cfg || cfg.theme===el.dataset.look)return;
  const switchTheme=()=>{
    cfg.theme=el.dataset.look;
    sync();
    save();
  };
  if(motionOn() && document.startViewTransition)document.startViewTransition(switchTheme);
  else switchTheme();
});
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
const tech=JSON.parse($('#catalog').textContent);
const colors={
 php:'#7568c8',html:'#da562c',css:'#426be8',js:'#d29a09',ts:'#2074c9',
 laravel:'#f34444',react:'#009fc6',vue:'#0aae80',java:'#d56720',rust:'#955334',
 python:'#3177b6',go:'#099fc9',cpp:'#285fa3',csharp:'#7e40c3',sql:'#356094',
 swift:'#e84f36',kotlin:'#9463ef',angular:'#df2459',svelte:'#ed5735',ruby:'#c52e45',
 web:'#3c71dc',general:'#6c56e5',data:'#127399',mobile:'#d43d8e',scripts:'#00876e',systems:'#6073a9',tools:'#3884d4'
};
const languageBox=$('#technologies'),searchTech=$('#find-language'),category=$('#category');
const selectedFilter=$('#only-selected'),bulk=$('#select-all');
let selectedOnly=false,visibleKeys=[];
const normalize=s=>s.toLowerCase().trim().replace(/^\./,'');
const presets=[
 ['Laravel + React',['php','laravel','html','css','ts','react']],
 ['Laravel + Vue',['php','laravel','html','css','js','vue']],
 ['React + TS',['html','css','ts','react']],
 ['Rust + React',['rust','html','css','ts','react']],
 ['Python + SQL',['python','sql']],
 ['Go + Docker',['go','dockerfile','yaml']]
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
  btn.onclick=()=>{resetFilters();setStack(keys)};return btn;
}
const presetButtons=presets.map(([label,keys])=>{
  const button=presetButton(label,keys);$('#presets').append(button);return button;
});
const techButtons=new Map();
for(const [key,label,group,aliases] of tech){
  const btn=document.createElement('button');
  btn.dataset.tech=key;btn.style.setProperty('--tech',colors[key]||colors[group]);
  btn.innerHTML='<i aria-hidden="true"></i><span></span>'+icon('Check');
  btn.querySelector('span').textContent=label;
  btn.onclick=()=>setStack(cfg.languages.includes(key)?cfg.languages.filter(k=>k!==key):[...cfg.languages,key]);
  languageBox.append(btn);
  techButtons.set(key,{btn,terms:[key,label,...aliases.split(' ')].map(normalize)});
}
function filterTech(){
  const query=normalize(searchTech.value);
  const keys=new Set(cfg.languages);
  visibleKeys=[];
  for(const [key,,group] of tech){
    const {btn,terms}=techButtons.get(key);
    const exact=terms.includes(query);
    const hit=!query || exact || (query.length>1 && terms.some(s=>s.includes(query)));
    btn.hidden=!hit || (!!category.value && category.value!==group) || (selectedOnly&&!keys.has(key));
    btn.style.order=query && exact ? '-1' : '0';
    const pressed=String(keys.has(key));
    if(btn.getAttribute('aria-pressed')!==pressed)btn.setAttribute('aria-pressed',pressed);
    if(!btn.hidden)visibleKeys.push(key);
  }
  selectedFilter.textContent='Выбрано '+keys.size+' из '+tech.length;
  selectedFilter.setAttribute('aria-pressed',String(selectedOnly));
  selectedFilter.title=selectedOnly?'Показать весь каталог':'Показать выбранные языки';
  bulk.disabled=!visibleKeys.length;
  const remove=visibleKeys.every(key=>keys.has(key));
  bulk.textContent=(remove?'Снять все':'Выбрать все')+(visibleKeys.length<tech.length && visibleKeys.length?' ('+visibleKeys.length+')':'');
  languageBox.hidden=!visibleKeys.length;
  $('.no-tech').hidden=!!visibleKeys.length;
}
function resetFilters(){
  searchTech.value='';category.value='';selectedOnly=false;languageBox.scrollTop=0;filterTech();
}
function changedFilter(){
  filterTech();languageBox.scrollTop=0;
  if(motionOn()&&!languageBox.hidden){
    languageBox.getAnimations().forEach(a=>a.cancel());
    languageBox.animate([{opacity:.55,transform:'translateY(4px)'},{opacity:1,transform:'none'}],{duration:195,easing:'cubic-bezier(.16,.76,.26,1)'});
  }
}
searchTech.oninput=changedFilter;
category.onchange=changedFilter;
$('#clear-filters').onclick=resetFilters;
selectedFilter.onclick=()=>{
  selectedOnly=!selectedOnly;searchTech.value='';category.value='';changedFilter();
};
bulk.onclick=()=>{
  const keys=new Set(cfg.languages);
  const remove=visibleKeys.every(key=>keys.has(key));
  for(const key of visibleKeys){if(remove)keys.delete(key);else keys.add(key);}
  setStack([...keys]);
};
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
  filterTech();
  presetButtons.forEach((btn,i)=>btn.setAttribute('aria-pressed',String(activeStack(presets[i][1]))));
  const implied=new Set();
  const needs={laravel:['php'],react:['js','html'],ts:['js'],vue:['js','html','css'],
    angular:['js','ts','html','css'],svelte:['js','html','css'],scss:['css'],cpp:['c'],objectivec:['c']};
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
$$('.switch[data-flag]').forEach(el=>el.onclick=()=>{
  if(!cfg)return;
  const obj=el.dataset.exe?cfg.apps:cfg,k=el.dataset.exe||el.dataset.flag;
  obj[k]=!obj[k];sync();save();
  if(!cfg.enabled)invalidate();
});
for(const key of ['delay','telegram_delay']){
  $('#'+key).oninput=e=>setRange(e.target);
  $('#'+key).onchange=e=>{invalidate();cfg[key]=+e.target.value;save();};
}
const pill=document.createElement('div');pill.id='pill';$('nav').prepend(pill);
pill.dataset.destination='0';
$$('nav button').forEach(el=>{
  const label=el.textContent;
  el.title=label;el.setAttribute('aria-label',label);
  el.onclick=()=>{
    if(el.hasAttribute('aria-current'))return;
    const direction=el.offsetTop>$('nav button[aria-current]').offsetTop?1:-1;
    $$('nav button').forEach(b=>b.removeAttribute('aria-current'));
    el.setAttribute('aria-current','page');
    moveLens(pill,el.offsetTop);
    $$('.view').forEach(v=>{
      v.hidden=v.id!==el.dataset.page;
      if(!v.hidden)v.style.setProperty('--direction',direction);
      v.classList.toggle('enter',!v.hidden);
    });
    $('#page-title').textContent=label;$('main').scrollTop=0;
    if(el.dataset.page==='words')renderWords();
    if(el.dataset.page==='stats')stats();
  }
});
$$('[data-win]').forEach(el=>el.onclick=()=>send(el.dataset.win));
for(const el of [$('#bar'),$('.brand')]){
  el.onmousedown=e=>{if(e.button===0&&!e.target.closest('button'))send(e.detail===2?'maximize':'drag')};
}
$('#exit').onclick=()=>send('quit');
$('#author').onclick=e=>{e.preventDefault();send('author')};
document.body.classList.toggle('sleep',!document.hasFocus());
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
 const phrase=/\s/.test(newValue.slice(pos).trim());
 const ms=cfg.speed==='instant'?(phrase?115:70):cfg.speed==='fast'||cfg.speed==='adaptive'?(phrase?190:100):(phrase?350:150);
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
 hideHint();
 stopLight();
  clearTimeout(wordTimer);clearTimeout(pauseTimer);seq++;pending=null;
}
function resetEditor(value,label){
 lastInput=null;demo=!!label;
 invalidate();edits.length=0;kept='';undoButton.disabled=true;editor.value=value;$('#result').textContent=label;
}
function check(mode){
 if(!cfg?.enabled||!editor.value.trim())return;
 if(mode!=='all' && (editor.selectionStart!==editor.value.length||editor.selectionEnd!==editor.selectionStart))return;
 const prefix=mode!=='all' && editor.value.startsWith(kept)?kept:'';
 pending={id:++seq,original:editor.value,mode,prefix};
 send('correct',{id:seq,caps_span:keepCaps?0:capsSpan,input:editor.value.slice(prefix.length),mode,start:!prefix||/[.!?]\s*$/.test(prefix)});
}
function undo(){
 invalidate();
 const previous=edits.pop();
 if(!previous)return;
 if(editor.value.startsWith(previous.text)){
   const oldValue=editor.value;
   if(previous.id&&editor.value===previous.text)send('editorUndo',{id:previous.id});
   if(previous.caps){capsSpan=0;keepCaps=true;}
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
 const pasted=e.inputType==='insertFromPaste';
 if(capsDown&&e.inputType==='insertText')capsSpan+=Array.from(e.data||'').length;
 else if(e.inputType==='deleteContentBackward')capsSpan=Math.max(0,capsSpan-1);
 else capsSpan=0;
 const delays=editorDelays(performance.now(),pasted);
 const ending=/[!?]\s*$/u.test(editor.value);
 if(!pasted && !ending && /\s$/u.test(editor.value))wordTimer=setTimeout(()=>check('space'),delays.word);
 pauseTimer=setTimeout(()=>check(pasted?'paste':'pause'),pasted?delays.paste:ending?delays.end:delays.pause);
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
const profiles={general:'Обычный',chat:'Чат',technical:'Технический',formal:'Деловой',programming:'Только код'};
const checks=new Map();
let programsKey='';
function programRows(){
 const key=JSON.stringify(Object.keys(cfg.apps));
 if(key!==programsKey){
   programsKey=key;
   const known=new Set(programs.map(([exe])=>exe));
   const extra=Object.keys(cfg.apps).filter(exe=>!known.has(exe));
   const labels={'ms-teams.exe':'Microsoft Teams','code.exe':'VS Code','librewolf.exe':'LibreWolf','chatgpt.exe':'ChatGPT','whatsapp.exe':'WhatsApp','vk.exe':'ВКонтакте'};
   const all=[...programs,...extra.map(exe=>[exe,labels[exe]||exe[0].toUpperCase()+exe.slice(1,-4),'AppWindow'])];
   const box=$('#app-list');box.replaceChildren();
   for(const [i,[exe,label,symbol,help]] of all.entries()){
     const row=document.createElement('div');row.className='setting';
     row.innerHTML='<span class="tile c'+(i%5)+'">'+icon(symbol)+'</span><span class="opt-label"></span><span class="category">'+icon('ChevronDown')+'<select></select></span><button class="switch" type="button" role="switch"></button>';
     const name=row.querySelector('.opt-label'),status=document.createElement('small');
     name.textContent=label;name.title=exe;status.setAttribute('role','status');
     status.textContent=checks.get(exe)||help||exe;name.append(status);
     const select=row.querySelector('select');select.setAttribute('aria-label','Профиль '+label);
     for(const [value,title] of Object.entries(profiles))select.add(new Option(title,value));
     select.onchange=()=>{cfg.profiles[exe]=select.value;save()};
     const button=row.querySelector('button');button.dataset.exe=exe;button.setAttribute('aria-label',label);
     button.onclick=()=>{cfg.apps[exe]=!cfg.apps[exe];sync();save()};
     if(extra.includes(exe) && !defaults.has(exe)){
       const remove=document.createElement('button');remove.className='icon-btn';remove.innerHTML=icon('Trash2');remove.title='Удалить профиль';
       remove.onclick=()=>{delete cfg.apps[exe];delete cfg.profiles[exe];sync();save()};row.append(remove);
     }
     box.append(row);
   }
   filterPrograms();
 }
 for(const button of $$('[data-exe]')){
   const exe=button.dataset.exe;
   button.closest('.setting').querySelector('select').value=cfg.profiles[exe]||'general';
   button.setAttribute('aria-checked',String(!!cfg.apps[exe]));
 }
}
const defaults=new Set(['chatgpt.exe','vk.exe','discord.exe','whatsapp.exe','slack.exe','ms-teams.exe','outlook.exe','code.exe','cursor.exe','vivaldi.exe','librewolf.exe','thunderbird.exe']);
function filterPrograms(){
 const q=$('#app-query').value.toLowerCase().trim();
 for(const row of $$('#app-list .setting')){
   const name=row.querySelector('.opt-label');
   row.hidden=!name.title.includes(q)&&!name.firstChild.textContent.toLowerCase().includes(q);
 }
}
$('#app-query').oninput=filterPrograms;
$('#new-app').onsubmit=e=>{
 e.preventDefault();
 let name=$('#program').value.trim().toLowerCase();
 if(!name.endsWith('.exe'))name+='.exe';
 if(!/^[\p{L}\d._() +\-]+\.exe$/u.test(name)||name.length>96){toast('Укажите только имя файла программы');return;}
 if(!Object.hasOwn(cfg.apps,name)){cfg.apps[name]=true;sync();save();}
 $('#app-query').value=name;filterPrograms();e.target.reset();
};
$('#startup').onclick=()=>send('startup',{on:$('#startup').getAttribute('aria-checked')!=='true'});
for(const action of ['export','import'])$('#'+action).onclick=()=>send(action);
$('#model-form').onsubmit=e=>{
 e.preventDefault();
 const name=$('#local-model').value.trim();
 if(!/^[a-zA-Z0-9._:/\-]*$/.test(name)||/cloud/i.test(name)){toast('Укажите имя локальной модели');return;}
 cfg.local_model=name;save();toast(name?'Имя модели сохранено':'Модель отключена');
};
$('#new-template').onsubmit=e=>{
 e.preventDefault();
 const key=$('#trigger').value.trim().toLowerCase(),value=$('#expansion').value.trim();
 if(!value)return;
 cfg.templates[key]=value;save();e.target.reset();renderTemplates();
};
function renderTemplates(){
 const list=$('#templates');list.replaceChildren();
 for(const [key,value] of Object.entries(cfg.templates)){
   const row=document.createElement('div');row.className='snippet';
   const edit=document.createElement('button');edit.title='Изменить';edit.innerHTML='<b></b><span></span>';
   edit.firstChild.textContent=key;edit.lastChild.textContent=value;
   edit.onclick=()=>{$('#trigger').value=key;$('#expansion').value=value;$('#expansion').focus()};
   const remove=document.createElement('button');remove.className='icon-btn';remove.innerHTML=icon('Trash2');remove.title='Удалить '+key;
   remove.onclick=()=>{delete cfg.templates[key];renderTemplates();save()};row.append(edit,remove);list.append(row);
 }
}
function confirmReset(selector,cmd){
 const button=$(selector),label=button.textContent;
 button.onclick=()=>{
  if(button.textContent===label){button.textContent='Подтвердить?';setTimeout(()=>button.textContent=label,3500);return;}
  button.textContent=label;send(cmd);
 };
}
confirmReset('#reset-stats','resetStats');confirmReset('#reset-memory','resetMemory');
function stats(){
 const m=cfg.memory;
 for(const id of ['typed','changes','saved','undone'])$('#'+id).textContent=m[id].toLocaleString('ru');
 const chart=$('#chart');
 const week=Array.from({length:7},(_,i)=>{
   const date=new Date();date.setDate(date.getDate()+i-6);
   const id=[date.getFullYear(),date.getMonth()+1,date.getDate()].map(n=>String(n).padStart(2,'0')).join('-');
   return [date.toLocaleDateString('ru',{weekday:'short'}),m.daily[id]||0];
 });
 const max=Math.max(1,...week.map(([,n])=>n));
 chart.replaceChildren();
 week.forEach(([label,n],i)=>{
    const col=document.createElement('div');col.setAttribute('role','listitem');
    col.innerHTML='<b>'+n+'</b><i></i><span>'+label+'</span>';const bar=col.querySelector('i');
    bar.style.height=(n?Math.max(6,96*n/max):3)+'px';
    if(motionOn()&&n)bar.animate([{transform:'scaleY(0)'},{transform:'scaleY(1)'}],{duration:420,delay:i*40,fill:'backwards',easing:'ease-out'});
    chart.append(col);
 });
 const terms=Object.values(m.terms).filter(n=>n>=3).length,pairs=Object.values(m.pairs).filter(n=>n>=2).length;
 $('#learning').textContent=(cfg.personalize?'Обучение включено. ':'Обучение выключено. ')+'Знакомых слов и имён — '+terms+', частых сочетаний — '+pairs+'. Слов и исключений в словаре — '+Object.keys(cfg.words).length+'.';
 const typos=$('#typos');typos.replaceChildren();
 for(const [term,n] of Object.entries(m.typos).sort((a,b)=>b[1]-a[1]).slice(0,8)){
    const chip=document.createElement('span');chip.textContent=term+' × '+n;typos.append(chip);
 }
 if(!typos.childElementCount)typos.textContent='Опечатки появятся после набора с включённым обучением.';
}
function hideHint(){$('#hint').hidden=true;}
function acceptHint(){
 const btn=$('#hint');
 if(btn.hidden||editor.value!==btn.original||editor.selectionStart!==editor.value.length||editor.selectionEnd!==editor.value.length)return;
 const original=editor.value;editor.value+=btn.tail;edits.push({original,text:editor.value,learn:[]});undoButton.disabled=false;
 hideHint();editor.focus();$('#result').textContent='Дополнено';sweep(original,editor.value);
}
$('#hint').onclick=acceptHint;
editor.addEventListener('keydown',e=>{
 if(e.key==='Tab'&&!e.shiftKey&&!$('#hint').hidden){e.preventDefault();acceptHint();}
 if(e.key==='Escape'||e.key.startsWith('Arrow'))hideHint();
});
editor.addEventListener('pointerdown',hideHint);

window.receive=msg=>{
 if(msg.startup!==undefined)$('#startup').setAttribute('aria-checked',String(msg.startup));
 if(msg.notice){toast(msg.notice);if(msg.restored){invalidate();edits.length=0;kept='';undoButton.disabled=true;}return;}
 if(msg.stats){cfg.memory=msg.stats;if(!$('#stats').hidden)stats();return;}
 if(msg.check){
   const time=new Date(msg.at??Date.now()).toLocaleTimeString('ru-RU');
   const name=msg.program||'codex.exe',info=time+' — '+(msg.pasted?'Вставка':'Ввод')+'. '+checkMessages[msg.check];
   checks.set(name,info);
   const item=$$('[data-exe]').find(el=>el.dataset.exe===name);
   if(item)item.closest('.setting').querySelector('small').textContent=info;
   $('#last-check').textContent=name+' — '+info;
   return;
 }
 if(msg.cfg){
   if(cfg&&cfg.speed!==msg.cfg.speed){lastInput=null;invalidate();}
   cfg=msg.cfg;sync();
   $('#warning').hidden=msg.available;
   if(msg.failed)toast('Не удалось сохранить настройки на диске');
   return;
 }
 if(!pending||msg.id!==pending.id||editor.value!==pending.original)return;
 const {learn}=msg.result,{original,mode,prefix}=pending,text=prefix+msg.result.text;pending=null;
 if(mode!=='all' && (editor.selectionStart!==original.length||editor.selectionEnd!==original.length))return;
 if(msg.hint&&mode==='pause'&&cfg.suggestions&&text.length+msg.hint.length<=editor.maxLength){
   const btn=$('#hint');btn.original=text;btn.tail=msg.hint;btn.textContent=msg.hint+'   ⇥ Tab';btn.hidden=false;
 }
 if(text===original){
   if(mode==='all'||mode==='paste')$('#result').textContent=edits.at(-1)?.text===text?'Уже исправлено':'Нет правок';
   return;
 }
 if(mode==='space'&&/(?:^|\s);[\p{L}\d]+\s$/u.test(original))kept=text;
 edits.push({original,text,learn:demo?[]:learn,id:msg.id,caps:msg.result.caps_fixed});
 if(edits.length>16)edits.shift();
 editor.value=text;
 editor.setSelectionRange(text.length,text.length);
 if(msg.result.caps_fixed)capsSpan=0;
 if(document.activeElement===editor && (msg.result.caps_fixed||msg.result.language))send('editorApplied',{id:msg.id});
 undoButton.disabled=false;
 $('#result').textContent='Исправлено';
 sweep(original,text);
};
send('ready');
