.pragma library

function _tr(s) { return typeof qsTr === "function" ? qsTr(s) : s; }
function hookBootstrapScript() {
    return "(function(){"
        + "if(window.__mipo&&window.__mipo.__v===2)return 'ok';"
        + "var cLogs=[],nLogs=[],nSeq=1;"
        + "function pushC(lvl,args){try{var msg=[].slice.call(args).map(function(a){try{if(typeof a==='string')return a;return JSON.stringify(a);}catch(e){return String(a);}}).join(' ');cLogs.push({level:String(lvl),text:msg.slice(0,2000),ts:Date.now()});if(cLogs.length>200)cLogs.shift();}catch(e){}}"
        + "['log','info','warn','error','debug'].forEach(function(lvl){var orig=console[lvl];if(!orig||orig.__mipoWrapped)return;var fn=function(){pushC(lvl,arguments);return orig.apply(console,arguments);};fn.__mipoWrapped=true;console[lvl]=fn;});"
        + "window.addEventListener('error',function(e){pushC('error',['Uncaught Error:',e.message,e.filename+':'+e.lineno]);});"
        + "window.addEventListener('unhandledrejection',function(e){pushC('error',['UnhandledRejection:',e.reason]);});"
        + "if(typeof window.fetch==='function'&&!window.fetch.__mipoWrapped){"
        + "  var origFetch=window.fetch;"
        + "  var wf=function(input,init){"
        + "    var id='net_'+(nSeq++),started=Date.now(),method=((init&&init.method)||(typeof input==='object'&&input&&input.method)||'GET').toUpperCase(),url=String((typeof input==='string'?input:(input&&input.url))||'');"
        + "    var rec={request_id:id,type:'fetch',method:method,url:url,status:0,ok:false,duration_ms:0,started_at:started,response_text:''};"
        + "    nLogs.push(rec);if(nLogs.length>200)nLogs.shift();"
        + "    return origFetch.apply(this,arguments).then(function(res){"
        + "      rec.status=res.status;rec.ok=res.ok;rec.duration_ms=Date.now()-started;"
        + "      try{res.clone().text().then(function(t){rec.response_text=String(t||'').slice(0,32768);}).catch(function(){});}catch(e){}"
        + "      return res;"
        + "    },function(err){"
        + "      rec.status=0;rec.ok=false;rec.duration_ms=Date.now()-started;rec.error=String(err);"
        + "      throw err;"
        + "    });"
        + "  };"
        + "  wf.__mipoWrapped=true;window.fetch=wf;"
        + "}"
        + "if(window.XMLHttpRequest&&!XMLHttpRequest.prototype.open.__mipoWrapped){"
        + "  var origOpen=XMLHttpRequest.prototype.open,origSend=XMLHttpRequest.prototype.send;"
        + "  XMLHttpRequest.prototype.open=function(m,u){this.__mipoNet={request_id:'net_'+(nSeq++),type:'xhr',method:String(m||'GET').toUpperCase(),url:String(u||''),status:0,ok:false,duration_ms:0,started_at:0,response_text:''};return origOpen.apply(this,arguments);};"
        + "  XMLHttpRequest.prototype.open.__mipoWrapped=true;"
        + "  XMLHttpRequest.prototype.send=function(){"
        + "    var xhr=this,rec=xhr.__mipoNet;if(rec){rec.started_at=Date.now();nLogs.push(rec);if(nLogs.length>200)nLogs.shift();"
        + "    xhr.addEventListener('loadend',function(){rec.status=xhr.status;rec.ok=xhr.status>=200&&xhr.status<400;rec.duration_ms=Date.now()-rec.started_at;try{if(!xhr.responseType||xhr.responseType==='text')rec.response_text=String(xhr.responseText||'').slice(0,32768);}catch(e){}});}"
        + "    return origSend.apply(this,arguments);"
        + "  };"
        + "}"
        + "function findEl(ref,sel){"
        + "  if(ref){var el=document.querySelector('[data-mipo-ref=\"'+String(ref).replace(/\"/g,'')+'\"]');if(el)return el;}"
        + "  if(sel){try{return document.querySelector(sel);}catch(e){return null;}}"
        + "  return null;"
        + "}"
        + "function isVisible(el){"
        + "  if(!el||!el.getBoundingClientRect)return false;"
        + "  var r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)return false;"
        + "  var st=getComputedStyle(el);return st.display!=='none'&&st.visibility!=='hidden'&&st.opacity!=='0';"
        + "}"
        + "function setNativeVal(el,val){"
        + "  var proto=el.tagName==='TEXTAREA'?HTMLTextAreaElement.prototype:(el.tagName==='SELECT'?HTMLSelectElement.prototype:HTMLInputElement.prototype);"
        + "  var desc=Object.getOwnPropertyDescriptor(proto,'value');"
        + "  if(desc&&desc.set)desc.set.call(el,val);else el.value=val;"
        + "  el.dispatchEvent(new Event('input',{bubbles:true}));"
        + "  el.dispatchEvent(new Event('change',{bubbles:true}));"
        + "}"
        + "window.__mipo={"
        + "  __v:2,"
        + "  consoleLogs:cLogs,"
        + "  networkLogs:nLogs,"
        + "  snapshot:function(maxEls){"
        + "    var limit=maxEls>0?Math.min(maxEls,300):120,seq=1,els=[];"
        + "    var nodes=document.querySelectorAll('a,button,input,textarea,select,[role=\"button\"],[role=\"link\"],[role=\"tab\"],[role=\"checkbox\"],[role=\"switch\"],[role=\"textbox\"],[contenteditable=\"true\"],label,h1,h2,h3');"
        + "    for(var i=0;i<nodes.length&&els.length<limit;i++){"
        + "      var el=nodes[i];if(!isVisible(el))continue;"
        + "      var ref='e'+(seq++);el.setAttribute('data-mipo-ref',ref);"
        + "      var r=el.getBoundingClientRect(),tag=el.tagName.toLowerCase(),t=el.type?String(el.type):'';"
        + "      var txt=(el.getAttribute('aria-label')||el.innerText||el.textContent||el.placeholder||el.alt||'').replace(/\\s+/g,' ').trim().slice(0,120);"
        + "      var val=(tag==='input'||tag==='textarea'||tag==='select')?(t==='password'?'***':String(el.value||'').slice(0,120)):'';"
        + "      var item={ref:ref,tag:tag,name:txt,rect:{x:Math.round(r.left),y:Math.round(r.top),w:Math.round(r.width),h:Math.round(r.height)}};"
        + "      if(t)item.type=t;if(el.getAttribute('role'))item.role=el.getAttribute('role');"
        + "      if(el.href)item.href=String(el.href).slice(0,240);"
        + "      if(el.placeholder)item.placeholder=String(el.placeholder).slice(0,120);"
        + "      if(val)item.value=val;if(el.disabled)item.disabled=true;if(el.checked)item.checked=true;"
        + "      els.push(item);"
        + "    }"
        + "    return {url:location.href,title:document.title,readyState:document.readyState,"
        + "      viewport:{width:innerWidth,height:innerHeight,scrollX:Math.round(scrollX),scrollY:Math.round(scrollY)},"
        + "      text:String((document.body&&document.body.innerText)||'').slice(0,6000),elements:els};"
        + "  },"
        + "  findElements:function(query,selector){"
        + "    var snap=this.snapshot(250).elements,q=String(query||'').toLowerCase();"
        + "    if(selector){var matched=[];var list=document.querySelectorAll(selector);for(var i=0;i<list.length&&matched.length<50;i++){var r=list[i].getAttribute('data-mipo-ref');if(!r){r='e_q'+i;list[i].setAttribute('data-mipo-ref',r);}matched.push({ref:r,tag:list[i].tagName.toLowerCase(),text:String(list[i].innerText||list[i].textContent||list[i].value||'').trim().slice(0,160)});}return {elements:matched};}"
        + "    return {elements:snap.filter(function(item){return !q||item.name.toLowerCase().indexOf(q)>=0||(item.placeholder&&item.placeholder.toLowerCase().indexOf(q)>=0)||(item.href&&item.href.toLowerCase().indexOf(q)>=0);}).slice(0,50)};"
        + "  },"
        + "  click:function(ref,sel,x,y){"
        + "    var el=findEl(ref,sel);if(!el&&typeof x==='number'&&typeof y==='number')el=document.elementFromPoint(x,y);"
        + "    if(!el)return {ok:false,error:'Element not found'};"
        + "    el.scrollIntoView({block:'center',inline:'center'});"
        + "    var r=el.getBoundingClientRect(),cx=typeof x==='number'?x:r.left+r.width/2,cy=typeof y==='number'?y:r.top+r.height/2;"
        + "    ['mousedown','mouseup','click'].forEach(function(tp){el.dispatchEvent(new MouseEvent(tp,{bubbles:true,cancelable:true,clientX:cx,clientY:cy}));});"
        + "    if(typeof el.click==='function')try{el.click();}catch(e){}"
        + "    return {ok:true,tag:el.tagName.toLowerCase(),url:location.href,title:document.title};"
        + "  },"
        + "  fill:function(ref,sel,val){"
        + "    var el=findEl(ref,sel);if(!el)return {ok:false,error:'Element not found'};"
        + "    el.focus();if(el.isContentEditable){el.textContent=String(val||'');el.dispatchEvent(new Event('input',{bubbles:true}));}"
        + "    else setNativeVal(el,String(val||''));"
        + "    return {ok:true,tag:el.tagName.toLowerCase(),value_length:String(val||'').length};"
        + "  },"
        + "  typeText:function(text,ref,sel,submit){"
        + "    var el=(ref||sel)?findEl(ref,sel):(document.activeElement||document.body);"
        + "    if(!el)return {ok:false,error:'Target element not found'};"
        + "    el.focus();var t=String(text||'');"
        + "    if(el.isContentEditable){el.textContent=(el.textContent||'')+t;el.dispatchEvent(new Event('input',{bubbles:true}));}"
        + "    else if('value'in el){setNativeVal(el,String(el.value||'')+t);}"
        + "    if(submit){el.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',code:'Enter',keyCode:13,which:13,bubbles:true}));el.dispatchEvent(new KeyboardEvent('keyup',{key:'Enter',code:'Enter',keyCode:13,which:13,bubbles:true}));if(el.form&&typeof el.form.requestSubmit==='function')el.form.requestSubmit();else if(el.form&&typeof el.form.submit==='function')el.form.submit();}"
        + "    return {ok:true,typed:t.length,submitted:Boolean(submit)};"
        + "  },"
        + "  selectOption:function(ref,sel,val,lbl){"
        + "    var el=findEl(ref,sel);if(!el||el.tagName!=='SELECT')return {ok:false,error:'Select element not found'};"
        + "    var chosen=null;for(var i=0;i<el.options.length;i++){var o=el.options[i];if((val!==undefined&&o.value===String(val))||(lbl!==undefined&&o.text.trim()===String(lbl).trim())){el.selectedIndex=i;chosen=o.value;break;}}"
        + "    if(chosen===null)return {ok:false,error:'Option not found'};"
        + "    el.dispatchEvent(new Event('change',{bubbles:true}));el.dispatchEvent(new Event('input',{bubbles:true}));"
        + "    return {ok:true,value:el.value};"
        + "  },"
        + "  pressKey:function(key,ref,sel,mods){"
        + "    var el=(ref||sel)?findEl(ref,sel):(document.activeElement||document.body);"
        + "    var k=String(key||'Enter'),opts={key:k,code:k,bubbles:true,cancelable:true,ctrlKey:!!(mods&&mods.indexOf('control')>=0),shiftKey:!!(mods&&mods.indexOf('shift')>=0),altKey:!!(mods&&mods.indexOf('alt')>=0),metaKey:!!(mods&&mods.indexOf('meta')>=0)};"
        + "    if(k==='Enter')opts.keyCode=opts.which=13;else if(k==='Escape')opts.keyCode=opts.which=27;else if(k==='Tab')opts.keyCode=opts.which=9;"
        + "    el.dispatchEvent(new KeyboardEvent('keydown',opts));el.dispatchEvent(new KeyboardEvent('keyup',opts));"
        + "    if(k==='Enter'&&el&&el.form&&typeof el.form.requestSubmit==='function')el.form.requestSubmit();"
        + "    return {ok:true,key:k};"
        + "  },"
        + "  scroll:function(dir,amt,x,y,ref,sel){"
        + "    var target=(ref||sel)?findEl(ref,sel):window;var d=typeof amt==='number'?amt:500;"
        + "    if(typeof x==='number'||typeof y==='number'){target.scrollTo(Number(x||0),Number(y||0));}"
        + "    else{var dx=dir==='left'?-d:(dir==='right'?d:0),dy=dir==='up'?-d:(dir==='top'?-999999:(dir==='bottom'?999999:d));"
        + "      if(dir==='top'||dir==='bottom')window.scrollTo(0,dy<0?0:document.documentElement.scrollHeight);else target.scrollBy(dx,dy);}"
        + "    return {ok:true,scrollX:Math.round(scrollX),scrollY:Math.round(scrollY)};"
        + "  }"
        + "};"
        + "return 'ok';"
        + "})();";
}

function describeMcpAction(toolName, args) {
    args = args || ({});
    switch (String(toolName || "")) {
    case "browser.open_tab": return _tr("打开 AI 标签页") + (args.url ? " · " + String(args.url) : "");
    case "browser.open_private_window": return _tr("打开 AI 隐私测试页") + (args.url ? " · " + String(args.url) : "");
    case "browser.navigate": return _tr("访问网址 · ") + String(args.url || "");
    case "browser.get_page_snapshot":
    case "browser.snapshot_dom": return _tr("读取页面 DOM 结构快照");
    case "browser.read_page": return _tr("提取页面文本内容");
    case "browser.find_elements": return _tr("查找页面元素 · ") + String(args.query || args.selector || "");
    case "browser.element_click":
    case "browser.click": return _tr("鼠标点击 · ") + String(args.ref || args.selector || ("(" + (args.x || 0) + "," + (args.y || 0) + ")"));
    case "browser.element_fill": return _tr("填写表单 · ") + String(args.ref || args.selector || "");
    case "browser.type": return _tr("键盘输入 · ") + String(args.ref || args.selector || _tr("焦点元素"));
    case "browser.element_select": return _tr("选择下拉项 · ") + String(args.label || args.value || args.ref || "");
    case "browser.press_key": return _tr("按键 · ") + String(args.key || "Enter");
    case "browser.scroll": return _tr("滚动页面 · ") + String(args.direction || "down");
    case "browser.capture_screenshot":
    case "browser.screenshot": return _tr("截取 AI 操作区画面");
    case "browser.read_console": return _tr("读取控制台日志");
    case "browser.read_network": return _tr("读取网络请求记录");
    default: return String(toolName || _tr("AI 操作"));
    }
}
