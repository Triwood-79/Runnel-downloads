const HOST="com.reservoir.capture";
async function menus(){
  await chrome.contextMenus.removeAll();
  chrome.contextMenus.create({id:"collect",title:"收集到 Runnel",contexts:["selection"]});
  chrome.contextMenus.create({id:"annotate",title:"收集并备注…",contexts:["selection"]});
}
chrome.runtime.onInstalled.addListener(()=>void menus());
chrome.runtime.onStartup.addListener(()=>void menus());
async function send(message){
  try{return await chrome.runtime.sendNativeMessage(HOST,message);}
  catch{return {ok:false,error:"未连接到本机 Runnel，请打开软件并完成本地连接设置。"};}
}
chrome.contextMenus.onClicked.addListener((info,tab)=>{void(async()=>{
  if(!["collect","annotate"].includes(info.menuItemId)||!tab?.id)return;
  if(info.editable){await chrome.action.setBadgeText({text:"!"});await chrome.action.setTitle({title:"请在阅读内容中选择文字；输入框内不启用右键收集。"});return;}
  const text=info.selectionText||"",url=info.frameUrl||info.pageUrl||tab.url||"";
  if(!text.trim()||text.length>1000000||!/^https?:\/\//i.test(url))return;
  let html=null;
  try {
    const results=await chrome.scripting.executeScript({target:{tabId:tab.id,frameIds:[info.frameId||0]},func:()=>{
      const selected=getSelection();if(!selected?.rangeCount)return null;
      const container=document.createElement("div");container.append(selected.getRangeAt(0).cloneContents());
      for(const node of container.querySelectorAll("script,style,iframe,object,embed,link,meta"))node.remove();
      for(const node of container.querySelectorAll("*")){
        for(const attr of [...node.attributes])if(attr.name.toLowerCase().startsWith("on"))node.removeAttribute(attr.name);
        for(const name of ["href","src"]){const value=node.getAttribute(name);if(value)try{const url=new URL(value,document.baseURI);if(["http:","https:"].includes(url.protocol))node.setAttribute(name,url.href);else node.removeAttribute(name);}catch{node.removeAttribute(name);}}
      }
      return {text:selected.toString(),html:container.innerHTML};
    }});
    const result=results[0]?.result;
    if(result?.text===text&&result.html.length<=2000000)html=result.html;
  }catch{}
  const reply=await send({v:1,action:info.menuItemId,text,html,title:tab.title||"",url});
  await chrome.action.setBadgeText({text:reply.ok?"":"!"});
  await chrome.action.setTitle({title:reply.ok?"已交给 Runnel，点击绿色勾号后才会保存":reply.error||"本次收集未开始"});
})().catch(()=>{});});
chrome.runtime.onMessage.addListener((message,_sender,respond)=>{
  if(message?.action!=="status")return false;
  void send({v:1,action:"status"}).then(respond);return true;
});
